//! Independently drawn vector controls; no vendor icon assets or icon fonts.
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Icon {
    DualDialogue,
    Collaboration,
    Split,
    Views,
    PageView,
    ScriptPage,
    BookOpen,
    NamesDatabase,
    Television,
    Export,
    Import,
    Board,
    SceneMapping,
    Title,
    Stats,
    Eye,
    Feedback,
    Timer,
    Microphone,
    Focus,
    Moon,
    AppearanceMixed,
    Print,
    Image,
    Open,
    ProjectFile,
    Save,
    Find,
    Proofreading,
    Cards,
    SlideBeat,
    SlideSorter,
    Present,
    Undo,
    Redo,
    Documents,
    Home,
    Plus,
    Close,
    Sun,
    Inspector,
    Fit,
    Ruler,
    Lock,
    Unlock,
    OutlineList,
    PopOut,
    SplitHorizontal,
    ElementSceneHeading,
    ElementAction,
    ElementCharacter,
    ElementDialogue,
    ElementParenthetical,
    ElementTransition,
    ElementShot,
    ElementGeneral,
    ElementCentered,
    ElementLyrics,
    Soundscapes,
    SoundscapeRain,
    SoundscapeCafe,
    SoundscapeFire,
    SoundscapeThunder,
    SoundscapeWind,
    Brain,
    WriterPreferences,
    AlignLeft,
    AlignCenter,
    AlignRight,
    AlignJustify,
    CloseCircle,
    Select,
    Pencil,
    Line,
    Arrow,
    Rectangle,
    Ellipse,
    Eraser,
    Delete,
    Pen,
    Nodes,
    CueAdd,
    CueDuplicate,
    CueSplit,
    CueMerge,
    CueOrder,
    CueFixOverlaps,
    CueEarlier,
    CueLater,
    CuesEarlier,
    CuesLater,
}
#[derive(Clone, Copy)]
pub(crate) enum FormattingIcon {
    Bold,
    Italic,
    Underline,
    Uppercase,
    Strikethrough,
}

/// Small control glyphs use the same material as the main icon set.
#[allow(dead_code)]
#[derive(Clone, Copy)]
pub(crate) enum Symbol {
    Minus,
    ChevronDown,
    ChevronUp,
    ChevronLeft,
    ChevronRight,
    DoubleArrow,
    ArrowLeft,
    ArrowRight,
    Keyboard,
    Quotes,
    Replacements,
    Cursor,
}

impl Icon {
    /// Every icon, for galleries and drawing tests.
    #[cfg(test)]
    pub(crate) const ALL: [Icon; 91] = [
        Icon::DualDialogue,
        Icon::Collaboration,
        Icon::Split,
        Icon::Views,
        Icon::PageView,
        Icon::ScriptPage,
        Icon::BookOpen,
        Icon::NamesDatabase,
        Icon::Television,
        Icon::Export,
        Icon::Import,
        Icon::Board,
        Icon::SceneMapping,
        Icon::Title,
        Icon::Stats,
        Icon::Eye,
        Icon::Feedback,
        Icon::Timer,
        Icon::Microphone,
        Icon::Focus,
        Icon::Moon,
        Icon::AppearanceMixed,
        Icon::Print,
        Icon::Image,
        Icon::Open,
        Icon::ProjectFile,
        Icon::Save,
        Icon::Find,
        Icon::Proofreading,
        Icon::Cards,
        Icon::SlideBeat,
        Icon::SlideSorter,
        Icon::Present,
        Icon::Undo,
        Icon::Redo,
        Icon::Documents,
        Icon::Home,
        Icon::Plus,
        Icon::Close,
        Icon::Sun,
        Icon::Inspector,
        Icon::Fit,
        Icon::Ruler,
        Icon::Lock,
        Icon::Unlock,
        Icon::OutlineList,
        Icon::PopOut,
        Icon::SplitHorizontal,
        Icon::ElementSceneHeading,
        Icon::ElementAction,
        Icon::ElementCharacter,
        Icon::ElementDialogue,
        Icon::ElementParenthetical,
        Icon::ElementTransition,
        Icon::ElementShot,
        Icon::ElementGeneral,
        Icon::ElementCentered,
        Icon::ElementLyrics,
        Icon::Soundscapes,
        Icon::SoundscapeRain,
        Icon::SoundscapeCafe,
        Icon::SoundscapeFire,
        Icon::SoundscapeThunder,
        Icon::SoundscapeWind,
        Icon::Brain,
        Icon::WriterPreferences,
        Icon::AlignLeft,
        Icon::AlignCenter,
        Icon::AlignRight,
        Icon::AlignJustify,
        Icon::CloseCircle,
        Icon::Select,
        Icon::Pencil,
        Icon::Line,
        Icon::Arrow,
        Icon::Rectangle,
        Icon::Ellipse,
        Icon::Eraser,
        Icon::Delete,
        Icon::Pen,
        Icon::Nodes,
        Icon::CueAdd,
        Icon::CueDuplicate,
        Icon::CueSplit,
        Icon::CueMerge,
        Icon::CueOrder,
        Icon::CueFixOverlaps,
        Icon::CueEarlier,
        Icon::CueLater,
        Icon::CuesEarlier,
        Icon::CuesLater,
    ];
}

/// A point on the 16 × 16 icon design grid.
type Pt = (f32, f32);

/// Pen over the 16-unit icon grid. Straight geometry snaps to physical pixels so hairlines stay
/// crisp, strokes have round caps and joins, and corners are softened with small radii.
struct Pen<'a> {
    p: &'a Painter,
    origin: Pos2,
    scale: f32,
    ppp: f32,
    width: f32,
    color: Color32,
    bg: Color32,
}

/// Stroke weight on the 16-unit grid; rendered weight snaps to whole physical pixels.
const STROKE_UNITS: f32 = 1.2;

impl<'a> Pen<'a> {
    fn new(p: &'a Painter, rect: Rect, color: Color32, bg: Color32) -> Self {
        let scale = (rect.width() / 16.0).max(0.0);
        let ppp = p.ctx().pixels_per_point().max(0.5);
        let px_width = (STROKE_UNITS * scale * ppp).round().max(1.0);
        Self {
            p,
            origin: rect.center() - Vec2::splat(8.0 * scale),
            scale,
            ppp,
            width: px_width / ppp,
            color,
            bg,
        }
    }

    /// Aligns a coordinate so odd-pixel strokes sit on pixel centers and even ones on edges.
    fn snap(&self, v: f32) -> f32 {
        let px = v * self.ppp;
        let odd = (self.width * self.ppp).round() as i32 % 2 == 1;
        (if odd { px.floor() + 0.5 } else { px.round() }) / self.ppp
    }

    fn at(&self, (x, y): Pt) -> Pos2 {
        self.origin + Vec2::new(x * self.scale, y * self.scale)
    }

    fn snapped(&self, pt: Pt) -> Pos2 {
        let p = self.at(pt);
        Pos2::new(self.snap(p.x), self.snap(p.y))
    }

    /// The ink color blended toward the background, for secondary detail.
    fn soft(&self, amount: f32) -> Color32 {
        self.color.lerp_to_gamma(self.bg, amount)
    }

    /// A single ink-derived material for every icon, including translucent animation ink.
    fn tone(&self, color: Color32, point: Pos2) -> Color32 {
        let t = ((point.y - self.origin.y) / (16.0 * self.scale).max(0.001)).clamp(0.0, 1.0);
        color
            .lerp_to_gamma(Color32::from_white_alpha(color.a()), 0.18 * (1.0 - t))
            .lerp_to_gamma(Color32::from_black_alpha(color.a()), 0.18 * t)
    }

    fn edge_tone(&self, color: Color32, point: Pos2, normal: Vec2, strength: f32) -> Color32 {
        let base = self.tone(color, point);
        let light = -(normal.x + normal.y) * std::f32::consts::FRAC_1_SQRT_2 * strength;
        if light >= 0.0 {
            base.lerp_to_gamma(Color32::from_white_alpha(base.a()), 0.55 * light)
        } else {
            base.lerp_to_gamma(Color32::from_black_alpha(base.a()), -0.4 * light)
        }
    }

    /// Tessellate ink with egui's existing geometry and use the antialias fringe to recover
    /// edge normals. Background masks deliberately bypass this material.
    fn paint_ink(&self, shape: Shape) {
        match &shape {
            Shape::Circle(circle) if circle.fill != Color32::TRANSPARENT => {
                self.fill_px(
                    circle_points(circle.center, Vec2::splat(circle.radius), self.ppp),
                    circle.fill,
                );
                if circle.stroke.is_empty() {
                    return;
                }
            }
            Shape::Ellipse(ellipse) if ellipse.fill != Color32::TRANSPARENT => {
                self.fill_px(
                    circle_points(ellipse.center, ellipse.radius, self.ppp),
                    ellipse.fill,
                );
                if ellipse.stroke.is_empty() {
                    return;
                }
            }
            _ => {}
        }
        let mut mesh = egui::epaint::Mesh::default();
        let mut tessellator = egui::epaint::Tessellator::new(
            self.ppp,
            egui::epaint::TessellationOptions::default(),
            [1, 1],
            Vec::new(),
        );
        tessellator.tessellate_shape(shape, &mut mesh);
        let mut normals = vec![Vec2::ZERO; mesh.vertices.len()];
        for triangle in mesh.indices.chunks_exact(3) {
            let [a, b, c] = [
                &mesh.vertices[triangle[0] as usize],
                &mesh.vertices[triangle[1] as usize],
                &mesh.vertices[triangle[2] as usize],
            ];
            if ![a, b, c].iter().any(|vertex| vertex.color.a() == 0) {
                continue;
            }
            let ab = b.pos - a.pos;
            let ac = c.pos - a.pos;
            let area = ab.x * ac.y - ab.y * ac.x;
            if area.abs() < 1e-6 {
                continue;
            }
            let da = b.color.a() as f32 - a.color.a() as f32;
            let db = c.color.a() as f32 - a.color.a() as f32;
            let gradient = Vec2::new(da * ac.y - db * ab.y, ab.x * db - ac.x * da) / area;
            let normal = -gradient.normalized();
            for &index in triangle {
                if mesh.vertices[index as usize].color.a() > 0 {
                    normals[index as usize] += normal;
                }
            }
        }
        let strength = (self.width * self.ppp - 0.5).clamp(0.0, 1.0);
        let depth = (0.26 * self.scale).min((self.width - 1.0 / self.ppp).max(0.0) * 0.25);
        let count = mesh.vertices.len() as u32;
        let mut shaded = egui::epaint::Mesh::default();
        // Retain a flat center face; only the narrow perimeter receives directional light.
        for (vertex, normal) in mesh.vertices.iter().zip(&normals) {
            let mut face = *vertex;
            face.pos -= normal.normalized() * depth;
            face.color = self.tone(vertex.color, face.pos);
            shaded.vertices.push(face);
        }
        for (vertex, normal) in mesh.vertices.iter().zip(normals) {
            let mut edge = *vertex;
            edge.color = self.edge_tone(vertex.color, vertex.pos, normal.normalized(), strength);
            shaded.vertices.push(edge);
        }
        for triangle in mesh.indices.chunks_exact(3) {
            let solid: Vec<u32> = triangle
                .iter()
                .copied()
                .filter(|&i| mesh.vertices[i as usize].color.a() > 0)
                .collect();
            let fringe = solid.len() < 3;
            let offset = if fringe { count } else { 0 };
            shaded.add_triangle(
                triangle[0] + offset,
                triangle[1] + offset,
                triangle[2] + offset,
            );
            if fringe && solid.len() == 2 {
                let (a, b) = (solid[0], solid[1]);
                shaded.add_triangle(a, b, a + count);
                shaded.add_triangle(a + count, b, b + count);
            }
        }
        self.p.add(Shape::mesh(shaded));
    }

    /// Convex ink faces have a narrow inset bevel and an antialiased perimeter. Keeping a
    /// separate center face prevents edge lighting from spreading across the whole fill.
    fn fill_px(&self, mut points: Vec<Pos2>, color: Color32) {
        if color == Color32::TRANSPARENT {
            return;
        }
        points.dedup_by(|a, b| a.distance_sq(*b) < 1e-6);
        if points.len() > 2 && points[0].distance_sq(points[points.len() - 1]) < 1e-6 {
            points.pop();
        }
        if points.len() < 3 {
            return;
        }
        let count = points.len();
        let center = points
            .iter()
            .fold(Vec2::ZERO, |sum, point| sum + point.to_vec2())
            / count as f32;
        let center = center.to_pos2();
        let area: f32 = (0..count)
            .map(|i| {
                let a = points[i];
                let b = points[(i + 1) % count];
                a.x * b.y - b.x * a.y
            })
            .sum();
        let mut mesh = egui::epaint::Mesh::default();
        mesh.colored_vertex(center, self.tone(color, center));
        for (i, &point) in points.iter().enumerate() {
            let before = (point - points[(i + count - 1) % count]).normalized();
            let after = (points[(i + 1) % count] - point).normalized();
            let tangent = (before + after).normalized();
            let normal = Vec2::new(tangent.y, -tangent.x) * area.signum();
            let depth = (0.26 * self.scale).min(point.distance(center) * 0.4);
            let inset = point - normal * depth;
            mesh.colored_vertex(inset, self.tone(color, inset));
            mesh.colored_vertex(point, self.edge_tone(color, point, normal, 1.0));
            mesh.colored_vertex(point + normal / self.ppp, Color32::TRANSPARENT);
        }
        for i in 0..count {
            let a = 1 + i as u32 * 3;
            let b = 1 + ((i + 1) % count) as u32 * 3;
            mesh.add_triangle(0, a, b);
            for band in 0..2 {
                mesh.add_triangle(a + band, b + band, a + band + 1);
                mesh.add_triangle(a + band + 1, b + band, b + band + 1);
            }
        }
        self.p.add(Shape::mesh(mesh));
    }

    /// Strokes a polyline with round caps. Smooth runs are drawn as one path; vertices that
    /// turn sharply split the path and get a round join, so tight angles never miter into spikes.
    fn stroke_px(&self, mut pts: Vec<Pos2>, closed: bool, color: Color32) {
        pts.dedup_by(|a, b| (*a - *b).length() < 1e-3);
        if closed && pts.len() > 1 && (pts[0] - pts[pts.len() - 1]).length() < 1e-3 {
            pts.pop();
        }
        let n = pts.len();
        if n < 2 {
            return;
        }
        let stroke = Stroke::new(self.width, color);
        let radius = self.width / 2.0;
        let sharp: Vec<usize> = (0..n)
            .filter(|&i| {
                if !closed && (i == 0 || i == n - 1) {
                    return false;
                }
                let into = (pts[i] - pts[(i + n - 1) % n]).normalized();
                let out = (pts[(i + 1) % n] - pts[i]).normalized();
                into.dot(out) < 0.5
            })
            .collect();
        if sharp.is_empty() {
            if closed {
                self.paint_ink(Shape::closed_line(pts, stroke));
            } else {
                for end in [pts[0], pts[n - 1]] {
                    self.paint_ink(Shape::circle_filled(end, radius, color));
                }
                self.paint_ink(Shape::line(pts, stroke));
            }
            return;
        }
        let (seq, mut cuts) = if closed {
            let start = sharp[0];
            let mut seq = pts.clone();
            seq.rotate_left(start);
            seq.push(seq[0]);
            let mut cuts: Vec<usize> = sharp.iter().map(|&i| (i + n - start) % n).collect();
            cuts.extend([0, n]);
            (seq, cuts)
        } else {
            let mut cuts = sharp.clone();
            cuts.extend([0, n - 1]);
            (pts, cuts)
        };
        cuts.sort_unstable();
        cuts.dedup();
        for &cut in &cuts {
            self.paint_ink(Shape::circle_filled(seq[cut], radius, color));
        }
        for pair in cuts.windows(2) {
            self.paint_ink(Shape::line(seq[pair[0]..=pair[1]].to_vec(), stroke));
        }
    }

    /// Straight segments with optionally rounded corners, aligned to the pixel grid.
    fn path_in(&self, pts: &[Pt], radius: f32, closed: bool, color: Color32) {
        let px: Vec<Pos2> = pts.iter().map(|&pt| self.snapped(pt)).collect();
        let points = soften(&px, radius * self.scale, closed);
        self.stroke_px(points, closed, color);
    }

    fn path(&self, pts: &[Pt], radius: f32, closed: bool) {
        self.path_in(pts, radius, closed, self.color);
    }

    fn line(&self, a: Pt, b: Pt) {
        self.path(&[a, b], 0.0, false);
    }

    /// Free-form smooth geometry (arcs, béziers), not pixel-snapped.
    fn curve(&self, pts: &[Pt], closed: bool) {
        let px = pts.iter().map(|&pt| self.at(pt)).collect();
        self.stroke_px(px, closed, self.color);
    }

    /// Fills a convex polygon, with optionally rounded corners.
    fn fill(&self, pts: &[Pt], radius: f32, color: Color32) {
        let px: Vec<Pos2> = pts.iter().map(|&pt| self.snapped(pt)).collect();
        let points = soften(&px, radius * self.scale, true);
        if color == self.bg {
            self.p
                .add(Shape::convex_polygon(points, color, Stroke::NONE));
        } else {
            self.fill_px(points, color);
        }
    }

    fn rect_pts(x: f32, y: f32, w: f32, h: f32) -> [Pt; 4] {
        [(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
    }

    fn rrect(&self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        self.path(&Self::rect_pts(x, y, w, h), r, true);
    }

    fn rrect_filled(&self, x: f32, y: f32, w: f32, h: f32, r: f32, fill: Color32) {
        self.fill(&Self::rect_pts(x, y, w, h), r, fill);
    }

    /// A rounded rectangle with a background-colored fill, hiding anything behind it.
    fn rrect_opaque(&self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        self.rrect_filled(x, y, w, h, r, self.bg);
        self.rrect(x, y, w, h, r);
    }

    fn ring(&self, c: Pt, r: f32) {
        self.paint_ink(Shape::circle_stroke(
            self.at(c),
            r * self.scale,
            Stroke::new(self.width, self.color),
        ));
    }

    fn dot(&self, c: Pt, r: f32) {
        self.paint_ink(Shape::circle_filled(self.at(c), r * self.scale, self.color));
    }

    fn bullets(&self, x: f32, ys: &[f32], line_from: f32, line_to: f32) {
        for &y in ys {
            self.dot((x, y), 1.0);
            self.line((line_from, y), (line_to, y));
        }
    }

    /// A small arrowhead (chevron) with its tip at `tip`.
    fn head(&self, tip: Pt, a: Pt, b: Pt) {
        self.path(&[a, tip, b], 0.0, false);
    }
}

fn circle_points(center: Pos2, radius: Vec2, ppp: f32) -> Vec<Pos2> {
    let count = (radius.max_elem() * ppp * TAU).ceil().clamp(8.0, 64.0) as usize;
    (0..count)
        .map(|i| {
            let angle = i as f32 * TAU / count as f32;
            center + radius * Vec2::angled(angle)
        })
        .collect()
}

#[derive(Clone, Copy)]
pub(crate) enum WindowIcon {
    Close,
    Minimize,
    Maximize,
    Restore,
    Fullscreen(bool),
}

pub(crate) fn draw_window_icon(
    painter: &Painter,
    rect: Rect,
    icon: WindowIcon,
    ink: Color32,
    background: Color32,
) {
    let glyph = Pen::new(painter, rect, ink, background);
    match icon {
        WindowIcon::Close => draw(painter, rect, Icon::Close, ink, background),
        WindowIcon::Minimize => draw_symbol(painter, rect, Symbol::Minus, ink),
        WindowIcon::Maximize => glyph.rrect(3.5, 3.5, 9.0, 9.0, 1.0),
        WindowIcon::Restore => {
            glyph.rrect(3.0, 5.5, 7.5, 7.5, 0.8);
            glyph.path(
                &[
                    (5.5, 5.5),
                    (5.5, 3.0),
                    (13.0, 3.0),
                    (13.0, 10.5),
                    (10.5, 10.5),
                ],
                0.8,
                false,
            );
        }
        WindowIcon::Fullscreen(active) => {
            let (corner, end) = if active { (2.5, 5.0) } else { (5.0, 2.5) };
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                glyph.path(
                    &[
                        (8.0 + x * corner, 8.0 + y * end),
                        (8.0 + x * corner, 8.0 + y * corner),
                        (8.0 + x * end, 8.0 + y * corner),
                    ],
                    0.0,
                    false,
                );
            }
        }
    }
}

pub(crate) fn draw_symbol(p: &Painter, rect: Rect, symbol: Symbol, color: Color32) {
    let mut d = Pen::new(p, rect, color, Color32::TRANSPARENT);
    match symbol {
        Symbol::Minus => d.line((3.0, 8.0), (13.0, 8.0)),
        Symbol::ChevronDown | Symbol::ChevronUp if rect.width() <= 6.0 => {
            d.width = (d.ppp.round().max(1.0)) / d.ppp;
            let points = if matches!(symbol, Symbol::ChevronDown) {
                [rect.left_top(), rect.center_bottom(), rect.right_top()]
            } else {
                [rect.left_bottom(), rect.center_top(), rect.right_bottom()]
            };
            d.stroke_px(points.to_vec(), false, color);
        }
        Symbol::ChevronDown => d.curve(&[(3.0, 5.5), (8.0, 10.5), (13.0, 5.5)], false),
        Symbol::ChevronUp => d.curve(&[(3.0, 10.5), (8.0, 5.5), (13.0, 10.5)], false),
        Symbol::ChevronLeft => d.curve(&[(10.5, 3.0), (5.5, 8.0), (10.5, 13.0)], false),
        Symbol::ChevronRight => d.curve(&[(5.5, 3.0), (10.5, 8.0), (5.5, 13.0)], false),
        Symbol::DoubleArrow => {
            let rect = if rect.width() <= 6.0 {
                rect
            } else {
                rect.shrink2(rect.size() * 0.2)
            };
            d.fill_px(
                vec![
                    rect.center_top(),
                    rect.min + Vec2::new(0.0, rect.height() / 3.0),
                    rect.min + Vec2::new(rect.width(), rect.height() / 3.0),
                ],
                color,
            );
            d.fill_px(
                vec![
                    rect.center_bottom(),
                    rect.min + Vec2::new(0.0, rect.height() * 2.0 / 3.0),
                    rect.min + Vec2::new(rect.width(), rect.height() * 2.0 / 3.0),
                ],
                color,
            );
        }
        Symbol::ArrowLeft => d.fill(&[(11.5, 2.5), (3.5, 8.0), (11.5, 13.5)], 0.3, color),
        Symbol::ArrowRight => d.fill(&[(4.5, 2.5), (12.5, 8.0), (4.5, 13.5)], 0.3, color),
        Symbol::Keyboard => {
            d.rrect(1.0, 3.0, 14.0, 10.0, 1.0);
            for y in [5.5, 8.0] {
                for x in [3.5, 5.8, 8.0, 10.2, 12.5] {
                    d.dot((x, y), 0.5);
                }
            }
            d.line((5.0, 10.5), (11.0, 10.5));
        }
        Symbol::Quotes => {
            for x in [3.0, 9.5] {
                d.rrect_filled(x, 6.0, 3.5, 3.5, 0.6, color);
                d.curve(&quad((x, 6.0), (x, 3.5), (x + 2.7, 3.0)), false);
            }
        }
        Symbol::Replacements => {
            d.line((2.0, 5.0), (14.0, 5.0));
            d.head((14.0, 5.0), (11.0, 2.0), (11.0, 8.0));
            d.line((14.0, 11.0), (2.0, 11.0));
            d.head((2.0, 11.0), (5.0, 8.0), (5.0, 14.0));
        }
        Symbol::Cursor => {
            d.line((8.0, 2.0), (8.0, 14.0));
            d.line((4.5, 2.0), (11.5, 2.0));
            d.line((4.5, 14.0), (11.5, 14.0));
        }
    }
}

/// Rounds the corners of a polyline by replacing each interior vertex with a quadratic curve.
fn soften(pts: &[Pos2], radius: f32, closed: bool) -> Vec<Pos2> {
    if radius <= 0.01 || pts.len() < 3 {
        return pts.to_vec();
    }
    let n = pts.len();
    let mut out = Vec::with_capacity(n * 6);
    for i in 0..n {
        let cur = pts[i];
        if !closed && (i == 0 || i == n - 1) {
            out.push(cur);
            continue;
        }
        let prev = pts[(i + n - 1) % n];
        let next = pts[(i + 1) % n];
        let (to_prev, to_next) = (prev - cur, next - cur);
        let d = radius
            .min(to_prev.length() / 2.0)
            .min(to_next.length() / 2.0);
        if d <= 0.01 {
            out.push(cur);
            continue;
        }
        let a = cur + to_prev.normalized() * d;
        let b = cur + to_next.normalized() * d;
        const STEPS: usize = 5;
        for step in 0..=STEPS {
            let t = step as f32 / STEPS as f32;
            let mt = 1.0 - t;
            out.push(Pos2::new(
                mt * mt * a.x + 2.0 * mt * t * cur.x + t * t * b.x,
                mt * mt * a.y + 2.0 * mt * t * cur.y + t * t * b.y,
            ));
        }
    }
    out
}

/// Points along a circular arc, angles in radians (0 = right, y grows downward).
fn arc(c: Pt, r: f32, from: f32, to: f32) -> Vec<Pt> {
    let steps = (((to - from).abs() / TAU) * 40.0).ceil().max(4.0) as usize;
    (0..=steps)
        .map(|i| {
            let a = from + (to - from) * i as f32 / steps as f32;
            (c.0 + r * a.cos(), c.1 + r * a.sin())
        })
        .collect()
}

/// Points along a quadratic bézier curve.
fn quad(a: Pt, control: Pt, b: Pt) -> Vec<Pt> {
    (0..=12)
        .map(|i| {
            let t = i as f32 / 12.0;
            let m = 1.0 - t;
            (
                m * m * a.0 + 2.0 * m * t * control.0 + t * t * b.0,
                m * m * a.1 + 2.0 * m * t * control.1 + t * t * b.1,
            )
        })
        .collect()
}

fn wrap_angle(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

/// The arc of a circle between two angles whose midpoint faces `via`.
fn arc_via(c: Pt, r: f32, from: f32, to: f32, via: f32) -> Vec<Pt> {
    let mut delta = wrap_angle(to - from);
    if wrap_angle(from + delta / 2.0 - via).abs() > FRAC_PI_2 {
        delta -= TAU * delta.signum();
    }
    arc(c, r, from, from + delta)
}

/// Outer and inner edges of the crescent left when a circle `(c2, r2)` bites into `(c1, r1)`.
fn crescent(c1: Pt, r1: f32, c2: Pt, r2: f32) -> (Vec<Pt>, Vec<Pt>) {
    let (dx, dy) = (c2.0 - c1.0, c2.1 - c1.1);
    let d = dx.hypot(dy);
    let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
    let h = (r1 * r1 - a * a).max(0.0).sqrt();
    let (ux, uy) = (dx / d, dy / d);
    let base = (c1.0 + a * ux, c1.1 + a * uy);
    let p1 = (base.0 - h * uy, base.1 + h * ux);
    let p2 = (base.0 + h * uy, base.1 - h * ux);
    let angle = |c: Pt, p: Pt| (p.1 - c.1).atan2(p.0 - c.0);
    let toward_c2 = dy.atan2(dx);
    let outer = arc_via(c1, r1, angle(c1, p1), angle(c1, p2), toward_c2 + PI);
    let inner = arc_via(c2, r2, angle(c2, p1), angle(c2, p2), toward_c2 + PI);
    (outer, inner)
}

/// Opens the folder's front flap around its lower edge while the back and tab stay fixed.
pub(crate) fn draw_open_folder(
    p: &Painter,
    rect: Rect,
    color: Color32,
    background: Color32,
    openness: f32,
) {
    let d = Pen::new(p, rect, color, background);
    let openness = openness.clamp(0.0, 1.0);
    d.path(
        &[
            (1.5, 12.5),
            (1.5, 3.5),
            (6.0, 3.5),
            (7.6, 5.3),
            (12.5, 5.3),
            (12.5, 13.0),
        ],
        1.0,
        false,
    );
    let top = 5.3 + 2.2 * openness;
    let front = [
        (1.5 + 1.5 * openness, top),
        (13.0 + 2.0 * openness, top),
        (13.0, 13.0),
        (1.5, 13.0),
    ];
    // Keep the moving flap off the pixel grid so it glides smoothly at small icon sizes.
    let points: Vec<Pos2> = front.iter().map(|&pt| d.at(pt)).collect();
    let points = soften(&points, d.scale, true);
    d.p.add(Shape::convex_polygon(points.clone(), d.bg, Stroke::NONE));
    d.stroke_px(points, true, d.color);
}

/// Raises the lower window sash inside a stationary frame, revealing an opening below it.
pub(crate) fn draw_views(p: &Painter, rect: Rect, color: Color32, openness: f32) {
    let d = Pen::new(p, rect, color, Color32::TRANSPARENT);
    let openness = openness.clamp(0.0, 1.0);
    if openness <= 0.0 {
        d.rrect(1.5, 2.5, 13.0, 11.0, 1.6);
        d.line((1.5, 6.0), (14.5, 6.0));
        return;
    }

    let lift = 4.5 * openness;
    let pane_painter = p.with_clip_rect(Rect::from_min_max(d.at((1.5, 2.5)), d.at((14.5, 13.5))));
    let pane = Pen::new(&pane_painter, rect, color, Color32::TRANSPARENT);
    // Both rails move together; the top one disappears behind the upper frame.
    // Unsnapped coordinates keep the pane gliding between physical pixels.
    pane.curve(&[(1.5, 6.0 - lift), (14.5, 6.0 - lift)], false);
    pane.curve(&[(1.5, 13.5 - lift), (14.5, 13.5 - lift)], false);
    d.rrect(1.5, 2.5, 13.0, 11.0, 1.6);
}

/// Feeds a page out of the front slot while keeping the printer body stationary.
pub(crate) fn draw_print(
    p: &Painter,
    rect: Rect,
    color: Color32,
    background: Color32,
    progress: f32,
) {
    let d = Pen::new(p, rect, color, background);
    d.rrect(4.5, 1.5, 7.0, 4.2, 0.8);
    d.rrect(1.5, 5.5, 13.0, 6.0, 1.6);
    d.line((4.5, 9.0), (11.5, 9.0));
    d.dot((12.2, 7.6), 0.7);

    let progress = progress.clamp(0.0, 1.0);
    if progress <= 0.0 {
        return;
    }
    let offset = (1.0 - progress) * 5.5;
    let page_painter = p.with_clip_rect(Rect::from_min_max(d.at((0.0, 9.0)), rect.max));
    let page = Pen::new(&page_painter, rect, color, background);
    // Move the whole sheet behind the slot's clip, including its printed line.
    // Unsnapped coordinates let the paper glide between physical pixels.
    let points: Vec<Pos2> = Pen::rect_pts(4.5, 9.0 - offset, 7.0, 5.5)
        .into_iter()
        .map(|point| page.at(point))
        .collect();
    let points = soften(&points, 0.8 * page.scale, true);
    page.p.add(Shape::convex_polygon(
        points.clone(),
        background,
        Stroke::NONE,
    ));
    page.stroke_px(points, true, color);
    page.curve(&[(6.5, 11.2 - offset), (9.5, 11.2 - offset)], false);
}

/// Draws an eye with smoothly closing eyelids, from closed (0) to fully open (1).
pub(crate) fn draw_eye(p: &Painter, rect: Rect, color: Color32, openness: f32) {
    let d = Pen::new(p, rect, color, Color32::TRANSPARENT);
    let openness = openness.clamp(0.0, 1.0);
    if openness <= 0.001 {
        d.curve(&[(1.0, 8.0), (15.0, 8.0)], false);
        return;
    }
    let mut almond = quad((1.0, 8.0), (8.0, 8.0 - 7.8 * openness), (15.0, 8.0));
    almond.extend(
        quad((15.0, 8.0), (8.0, 8.0 + 7.8 * openness), (1.0, 8.0))
            .into_iter()
            .skip(1),
    );
    d.curve(&almond, true);
    d.paint_ink(Shape::ellipse_filled(
        d.at((8.0, 8.0)),
        Vec2::new(2.5, 2.5 * openness) * d.scale,
        color,
    ));
}

/// Rotates the complete history arrow, clockwise for redo and counterclockwise for undo.
pub(crate) fn draw_history(p: &Painter, rect: Rect, color: Color32, redo: bool, turns: f32) {
    let d = Pen::new(p, rect, color, Color32::TRANSPARENT);
    let angle = turns.rem_euclid(1.0) * TAU * if redo { 1.0 } else { -1.0 };
    let (sin, cos) = angle.sin_cos();
    let rotate = |(x, y): Pt| {
        let x = if redo { 16.0 - x } else { x } - 8.0;
        let y = y - 8.0;
        (8.0 + x * cos - y * sin, 8.0 + x * sin + y * cos)
    };
    let mut path = vec![(3.0, 6.0), (9.5, 6.0)];
    path.extend(arc((9.5, 9.5), 3.5, -FRAC_PI_2, FRAC_PI_2));
    path.push((6.5, 13.0));
    let path: Vec<Pt> = path.into_iter().map(rotate).collect();
    d.curve(&path, false);
    let head = [(6.0, 2.8), (3.0, 6.0), (6.0, 9.2)].map(rotate);
    if angle == 0.0 {
        d.head(head[1], head[0], head[2]);
    } else {
        // Unsnapped points keep the arrowhead and shaft moving together smoothly.
        d.curve(&head, false);
    }
}

/// Keeps the stopwatch body fixed while its hands turn clockwise at a 12:1 ratio.
pub(crate) fn draw_timer(p: &Painter, rect: Rect, color: Color32, turns: f32) {
    let d = Pen::new(p, rect, color, Color32::TRANSPARENT);
    d.ring((8.0, 9.0), 5.6);
    d.line((6.4, 1.8), (9.6, 1.8));
    d.line((8.0, 1.8), (8.0, 3.4));
    d.line((12.2, 4.4), (13.4, 3.2));
    let hand_tip = |(x, y): Pt, angle: f32| {
        let (sin, cos) = angle.sin_cos();
        (8.0 + x * cos - y * sin, 9.0 + x * sin + y * cos)
    };
    // Unsnapped hand endpoints keep each tick smooth at status-bar icon sizes.
    d.curve(&[(8.0, 9.0), hand_tip((0.0, -3.0), turns * TAU)], false);
    d.curve(
        &[(8.0, 9.0), hand_tip((2.2, 1.2), turns * TAU / 12.0)],
        false,
    );
}

/// A music note that bounces on each beat and sways in alternating directions.
pub(crate) fn draw_dancing_note(
    p: &Painter,
    rect: Rect,
    color: Color32,
    beats: f32,
    strength: f32,
) {
    let d = Pen::new(p, rect, color, Color32::TRANSPARENT);
    let strength = strength.clamp(0.0, 1.0);
    let sway = (beats * PI).sin() * strength;
    let bounce = (beats * PI).sin().powi(2) * strength;
    let (sin, cos) = (0.18 * sway).sin_cos();
    let scale = 1.0 + 0.04 * bounce;
    let dance = |(x, y): Pt| {
        let (x, y) = ((x - 8.0) * scale, (y - 8.0) * scale);
        (
            8.0 + x * cos - y * sin + 0.25 * sway,
            8.0 + x * sin + y * cos - 0.8 * bounce,
        )
    };
    let stem: Vec<Pt> = [(8.0, 11.4), (8.0, 3.2)].into_iter().map(dance).collect();
    d.curve(&stem, false);
    let mut flag = quad((8.0, 3.2), (8.5, 5.1), (11.3, 6.0));
    flag.extend(
        quad((11.3, 6.0), (13.0, 7.0), (11.3, 8.4))
            .into_iter()
            .skip(1),
    );
    let flag: Vec<Pt> = flag.into_iter().map(dance).collect();
    d.curve(&flag, false);
    let (tilt_sin, tilt_cos) = (-0.3_f32).sin_cos();
    let head = (0..32)
        .map(|i| {
            let angle = i as f32 * TAU / 32.0;
            let (x, y) = (2.35 * angle.cos(), 1.55 * angle.sin());
            d.at(dance((
                5.9 + x * tilt_cos - y * tilt_sin,
                11.7 + x * tilt_sin + y * tilt_cos,
            )))
        })
        .collect();
    d.fill_px(head, color);
}

/// A beveled magnifying glass with a sculpted neck and capsule grip, without a button frame.
pub(crate) fn draw_find(p: &Painter, rect: Rect, color: Color32, focus: f32) {
    let d = Pen::new(p, rect, color, Color32::TRANSPARENT);
    let focus = focus.clamp(0.0, 1.0);
    let center = (6.2 - 0.2 * focus, 6.2 + 0.1 * focus);
    draw_find_glass(&d, center, 0.15 * focus);

    if focus > 0.0 {
        let scale = 0.55 + 0.45 * focus;
        let letter_at =
            |(x, y): Pt, offset: f32| (center.0 + x * scale + offset, center.1 + y * scale);
        let outline = [(1.5, -2.5), (-1.5, -2.5), (-1.5, 2.5)];
        let crossbar = [(-1.5, -0.3), (1.0, -0.3)];
        // Faint offset strokes converge into one sharp letter as the lens settles.
        let blur = 0.45 * (1.0 - focus);
        let ghost_opacity = focus * (1.0 - focus) * 0.25;
        for (offset, opacity) in [(-blur, ghost_opacity), (blur, ghost_opacity), (0.0, focus)] {
            if opacity <= 0.0 {
                continue;
            }
            let letter = Pen::new(p, rect, color.gamma_multiply(opacity), Color32::TRANSPARENT);
            let outline: Vec<Pt> = outline.iter().map(|&pt| letter_at(pt, offset)).collect();
            let crossbar: Vec<Pt> = crossbar.iter().map(|&pt| letter_at(pt, offset)).collect();
            letter.curve(&outline, false);
            letter.curve(&crossbar, false);
        }
    }
}

fn draw_find_glass(d: &Pen<'_>, center: Pt, growth: f32) {
    let outer_radius = 4.9 + growth;
    let inner_radius = 3.65 + growth;
    // The reference's narrow waist and wider rounded handle are one continuous silhouette.
    let handle_at = |(along, across): Pt| {
        let diagonal = std::f32::consts::FRAC_1_SQRT_2;
        (
            center.0 + (along - across) * diagonal,
            center.1 + (along + across) * diagonal,
        )
    };
    let shoulder = (outer_radius * 0.9063, outer_radius * 0.4226);
    let pinch = outer_radius + 0.65;
    let control = (
        shoulder.0 + (shoulder.1 - 0.45) * shoulder.1 / shoulder.0,
        0.45,
    );
    let mut profile = quad(shoulder, control, (pinch, 0.45));
    for step in 1..=12 {
        let t = step as f32 / 12.0;
        let ease = t * t * (3.0 - 2.0 * t);
        profile.push((pinch + 1.25 * t, 0.45 + 0.37 * ease));
    }
    profile.push((10.6, 0.82));

    // A shared vertical tone keeps the lens, neck and grip visually continuous. All tones
    // come from the toolbar ink, including custom colors, rather than a fixed silver asset.
    let tone = |point: Pt| d.tone(d.color, d.at(point));
    let mut mesh = egui::epaint::Mesh::default();
    let outer_circle = arc(center, outer_radius, 0.0, TAU);
    let inner_circle = arc(center, inner_radius, 0.0, TAU);
    for (&outer, &inner) in outer_circle.iter().zip(&inner_circle) {
        mesh.colored_vertex(d.at(outer), tone(outer));
        mesh.colored_vertex(d.at(inner), tone(inner));
    }
    for section in 0..outer_circle.len() - 1 {
        let i = section as u32 * 2;
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i + 1, i + 3, i + 2);
    }
    let start = mesh.vertices.len() as u32;
    for &(along, half_width) in &profile {
        for across in [-half_width, half_width] {
            let point = handle_at((along, across));
            mesh.colored_vertex(d.at(point), tone(point));
        }
    }
    for section in 0..profile.len() - 1 {
        let i = start + section as u32 * 2;
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i + 1, i + 3, i + 2);
    }
    let cap: Vec<Pt> = arc((10.6, 0.0), 0.82, -FRAC_PI_2, FRAC_PI_2)
        .into_iter()
        .map(handle_at)
        .collect();
    let tip_center = handle_at((10.6, 0.0));
    let start = mesh.vertices.len() as u32;
    mesh.colored_vertex(d.at(tip_center), tone(tip_center));
    for &point in &cap {
        mesh.colored_vertex(d.at(point), tone(point));
    }
    for section in 0..cap.len() - 1 {
        mesh.add_triangle(
            start,
            start + section as u32 + 1,
            start + section as u32 + 2,
        );
    }

    let angle = shoulder.1.atan2(shoulder.0);
    let mut outline = arc(
        center,
        outer_radius,
        PI / 4.0 + angle,
        TAU + PI / 4.0 - angle,
    );
    outline.extend(profile.iter().skip(1).map(|&(u, v)| handle_at((u, -v))));
    outline.extend(cap.iter().skip(1).copied());
    outline.extend(
        profile
            .iter()
            .rev()
            .skip(1)
            .map(|&(u, v)| handle_at((u, v))),
    );
    outline.pop(); // Closing edge already returns to the first shoulder point.

    // Shade the actual perimeter, including the concave shoulders, with a narrow bevel.
    // Its transparent fringe provides antialiasing without painting the clear lens hole.
    let mut bevel = |points: &[Pt], hole: bool| {
        let start = mesh.vertices.len() as u32;
        let count = points.len();
        let feather = (1.0 / (d.scale * d.ppp)).min(1.0);
        for (i, &(x, y)) in points.iter().enumerate() {
            let prev = points[(i + count - 1) % count];
            let next = points[(i + 1) % count];
            let tangent = Vec2::new(next.0 - prev.0, next.1 - prev.1).normalized();
            let normal = Vec2::new(tangent.y, -tangent.x) * if hole { -1.0 } else { 1.0 };
            let edge = d.edge_tone(d.color, d.at((x, y)), normal, 1.0);
            let inset = (x - normal.x * 0.26, y - normal.y * 0.26);
            mesh.colored_vertex(d.at(inset), tone(inset));
            mesh.colored_vertex(d.at((x, y)), edge);
            mesh.colored_vertex(
                d.at((x + normal.x * feather, y + normal.y * feather)),
                Color32::TRANSPARENT,
            );
        }
        for section in 0..count {
            let a = start + section as u32 * 3;
            let b = start + ((section + 1) % count) as u32 * 3;
            for band in 0..2 {
                mesh.add_triangle(a + band, b + band, a + band + 1);
                mesh.add_triangle(a + band + 1, b + band, b + band + 1);
            }
        }
    };
    bevel(&outline, false);
    bevel(&inner_circle[..inner_circle.len() - 1], true);
    d.p.add(Shape::mesh(mesh));
}

/// Full-size letterforms that transform continuously from plain text into their style.
pub(crate) fn draw_formatting(
    p: &Painter,
    rect: Rect,
    color: Color32,
    icon: FormattingIcon,
    amount: f32,
) {
    let mut d = Pen::new(p, rect, color, Color32::TRANSPARENT);
    let amount = amount.clamp(0.0, 1.0);
    match icon {
        FormattingIcon::Bold => {
            d.width += 0.85 * amount * d.scale;
            d.curve(&[(4.5, 2.5), (4.5, 13.5)], false);
            let mut upper = quad((4.5, 2.5), (11.0, 2.5), (11.0, 5.25));
            upper.extend(
                quad((11.0, 5.25), (11.0, 8.0), (4.5, 8.0))
                    .into_iter()
                    .skip(1),
            );
            d.curve(&upper, false);
            let mut lower = quad((4.5, 8.0), (11.5, 8.0), (11.5, 10.75));
            lower.extend(
                quad((11.5, 10.75), (11.5, 13.5), (4.5, 13.5))
                    .into_iter()
                    .skip(1),
            );
            d.curve(&lower, false);
        }
        FormattingIcon::Italic => {
            let lean = |(x, y): Pt| (x + (8.0 - y) * 0.22 * amount, y);
            for line in [
                [(5.0, 2.5), (11.0, 2.5)],
                [(8.0, 2.5), (8.0, 13.5)],
                [(5.0, 13.5), (11.0, 13.5)],
            ] {
                let line: Vec<Pt> = line.into_iter().map(lean).collect();
                d.curve(&line, false);
            }
        }
        FormattingIcon::Underline => {
            let mut letter = vec![(4.4, 2.5), (4.4, 8.5)];
            letter.extend(
                quad((4.4, 8.5), (4.4, 11.3), (8.0, 11.3))
                    .into_iter()
                    .skip(1),
            );
            letter.extend(
                quad((8.0, 11.3), (11.6, 11.3), (11.6, 8.5))
                    .into_iter()
                    .skip(1),
            );
            letter.push((11.6, 2.5));
            d.curve(&letter, false);
            if amount > 0.0 {
                d.curve(&[(3.7, 14.0), (3.7 + 8.6 * amount, 14.0)], false);
            }
        }
        FormattingIcon::Uppercase => {
            for x in [1.5, 9.0] {
                draw_case_letter(&d, x, amount);
            }
        }
        FormattingIcon::Strikethrough => {
            let mut letter = quad((11.3, 4.0), (9.8, 2.5), (7.8, 2.5));
            for (from, control, to) in [
                ((7.8, 2.5), (4.5, 2.5), (4.5, 5.2)),
                ((4.5, 5.2), (4.5, 7.0), (8.0, 8.0)),
                ((8.0, 8.0), (11.5, 9.0), (11.5, 10.8)),
                ((11.5, 10.8), (11.5, 13.5), (8.0, 13.5)),
                ((8.0, 13.5), (5.7, 13.5), (4.3, 12.0)),
            ] {
                letter.extend(quad(from, control, to).into_iter().skip(1));
            }
            d.curve(&letter, false);
            if amount > 0.0 {
                d.curve(&[(2.8, 8.0), (2.8 + 10.4 * amount, 8.0)], false);
            }
        }
    }
}

/// Raises a lowercase a into a capital A, straightening its bowl into the two legs.
fn draw_case_letter(d: &Pen<'_>, x: f32, amount: f32) {
    let mix = |from: f32, to: f32| from + (to - from) * amount;
    let left = (x + mix(0.4, 0.0), mix(9.3, 13.5));
    let top = (x + 2.5, mix(5.0, 2.5));
    let right = (x + mix(4.6, 5.0), left.1);
    let mut arch = quad(left, (x + mix(0.4, 1.25), mix(5.0, 8.0)), top);
    arch.extend(
        quad(top, (x + mix(4.6, 3.75), mix(5.0, 8.0)), right)
            .into_iter()
            .skip(1),
    );
    d.curve(&arch, false);
    if amount < 1.0 {
        let fading = Pen {
            color: d.color.gamma_multiply(1.0 - amount),
            ..*d
        };
        let bottom = (x + 2.5, 13.5);
        let mut bowl = quad(right, (right.0, bottom.1), bottom);
        bowl.extend(quad(bottom, (left.0, bottom.1), left).into_iter().skip(1));
        fading.curve(&bowl, false);
        fading.curve(&[(x + 4.6, 4.8), (x + 4.6, 13.5)], false);
    }
    if amount > 0.0 {
        let crossbar: Vec<Pos2> = [(x + 1.0, 9.1), (x + 4.0, 9.1)]
            .into_iter()
            .map(|pt| d.at(pt))
            .collect();
        d.stroke_px(crossbar, false, d.color.gamma_multiply(amount));
    }
}

/// Aligns the floppy above a computer drive and slides it behind the drive slot.
pub(crate) fn draw_save(
    p: &Painter,
    rect: Rect,
    color: Color32,
    background: Color32,
    progress: f32,
) {
    let d = Pen::new(p, rect, color, background);
    let progress = progress.clamp(0.0, 1.0);
    let align = egui::emath::ease_in_ease_out((progress / 0.35).min(1.0));
    let insert = ((progress - 0.3) / 0.7).clamp(0.0, 1.0);
    let slot_y = 10.6;
    let drive = Pen {
        color: color.gamma_multiply(align),
        bg: background.gamma_multiply(align),
        ..d
    };
    if align > 0.0 {
        drive.rrect_opaque(1.4, 8.6, 13.2, 5.8, 0.9);
        drive.dot((3.3, 12.6), 0.45);
        drive.curve(&[(10.6, 12.6), (12.7, 12.6)], false);
    }
    let scale = 1.0 - 0.42 * align;
    let top = 2.0 - 0.5 * align + 9.9 * insert;
    let mut clip = rect.intersect(p.clip_rect());
    // The drive's front panel hides the portion that has passed through the slot.
    if progress > 0.0 {
        let clip_y = 16.0 + (slot_y - 16.0) * align;
        clip.max.y = clip.max.y.min(d.at((0.0, clip_y)).y);
    }
    let disk_painter = p.with_clip_rect(clip);
    let disk_rect = Rect::from_min_size(
        d.at((8.0 - 8.0 * scale, top - 2.0 * scale)),
        rect.size() * scale,
    );
    let mut disk = Pen::new(&disk_painter, disk_rect, color, background);
    disk.width = d.width * (0.65 + 0.35 * scale);
    draw_floppy(&disk);
    if align > 0.0 {
        drive.curve(&[(3.3, slot_y), (12.7, slot_y)], false);
    }
}

fn draw_floppy(d: &Pen<'_>) {
    let outline: Vec<Pos2> = [
        (2.0, 2.0),
        (11.6, 2.0),
        (14.0, 4.4),
        (14.0, 14.0),
        (2.0, 14.0),
    ]
    .into_iter()
    .map(|pt| d.at(pt))
    .collect();
    let outline = soften(&outline, 1.3 * d.scale, true);
    d.p.add(Shape::convex_polygon(outline.clone(), d.bg, Stroke::NONE));
    d.stroke_px(outline, true, d.color);
    for (x, y, w, h, radius) in [(5.0, 2.0, 5.0, 3.6, 0.5), (4.5, 8.4, 7.0, 5.6, 0.9)] {
        let points: Vec<Pos2> = Pen::rect_pts(x, y, w, h)
            .into_iter()
            .map(|pt| d.at(pt))
            .collect();
        d.stroke_px(soften(&points, radius * d.scale, true), true, d.color);
    }
}

/// Throws a dart into the bullseye, then zooms in on the hit and settles.
pub(crate) fn draw_focus(p: &Painter, rect: Rect, color: Color32, progress: f32) {
    let progress = progress.clamp(0.0, 1.0);
    if progress <= 0.0 {
        draw(p, rect, Icon::Focus, color, Color32::TRANSPARENT);
        return;
    }
    let clipped = p.with_clip_rect(rect.intersect(p.clip_rect()));
    let mut d = Pen::new(&clipped, rect, color, Color32::TRANSPARENT);
    let impact = ((progress - 0.62) / 0.38).clamp(0.0, 1.0);
    let zoom = 1.0 + 0.08 * egui::emath::ease_in_ease_out(impact) + 0.18 * (impact * PI).sin();
    d.scale *= zoom;
    d.width *= zoom;
    d.origin = rect.center() - Vec2::splat(8.0 * d.scale);

    let board = egui::emath::ease_in_ease_out((progress / 0.25).min(1.0));
    d.ring((8.0, 8.0), 4.8 + 0.4 * board);
    d.dot((8.0, 8.0), 1.3 - 0.55 * board);
    let ticks = Pen {
        color: color.gamma_multiply(1.0 - board),
        ..d
    };
    for line in [
        [(8.0, 1.5), (8.0, 3.4)],
        [(8.0, 12.6), (8.0, 14.5)],
        [(1.5, 8.0), (3.4, 8.0)],
        [(12.6, 8.0), (14.5, 8.0)],
    ] {
        ticks.curve(&line, false);
    }
    let detail = Pen {
        color: color.gamma_multiply(0.65 * board),
        width: d.width * 0.55,
        ..d
    };
    detail.ring((8.0, 8.0), 2.7);
    for i in 0..6 {
        let angle = i as f32 * TAU / 6.0 + PI / 6.0;
        detail.curve(
            &[
                (8.0 + 3.0 * angle.cos(), 8.0 + 3.0 * angle.sin()),
                (8.0 + 4.7 * angle.cos(), 8.0 + 4.7 * angle.sin()),
            ],
            false,
        );
    }

    let flight = (progress / 0.62).min(1.0);
    let distance = 4.2 * (1.0 - flight * flight);
    let thrown = |(x, y): Pt| (x + distance, y - distance);
    let dart = Pen {
        color: color.gamma_multiply((progress / 0.12).min(1.0)),
        width: d.width * 0.55,
        ..d
    };
    // A slim point and rear shaft distinguish the dart from an arrowhead.
    dart.curve(&[thrown((8.0, 8.0)), thrown((9.15, 6.85))], false);
    dart.curve(&[thrown((10.7, 5.3)), thrown((13.2, 2.8))], false);
    for (shape, opacity) in [
        // Tapered barrel, then two broad flights at the tail.
        (
            &[(8.87, 6.57), (10.15, 4.75), (11.25, 5.85), (9.43, 7.13)][..],
            1.0,
        ),
        (
            &[(11.5, 4.5), (11.6, 2.2), (12.65, 2.15), (13.2, 2.8)][..],
            0.7,
        ),
        (
            &[(11.5, 4.5), (13.2, 2.8), (13.85, 3.35), (13.8, 4.4)][..],
            1.0,
        ),
    ] {
        let points = shape.iter().map(|&pt| dart.at(thrown(pt))).collect();
        dart.fill_px(points, dart.color.gamma_multiply(opacity));
    }
}

/// Two rounded hemispheres breathe gently while their folds brighten with each thought pulse.
pub(crate) fn draw_brain(p: &Painter, rect: Rect, color: Color32, pulse: f32) {
    let pulse = pulse.clamp(0.0, 1.0);
    let clipped = p.with_clip_rect(rect.intersect(p.clip_rect()));
    let mut d = Pen::new(&clipped, rect, color, Color32::TRANSPARENT);
    d.scale *= 1.0 + 0.055 * pulse;
    d.width *= 1.0 + 0.04 * pulse;
    d.origin = rect.center() - Vec2::splat(8.0 * d.scale);
    let mut left = vec![(8.0, 3.5)];
    for (from, control, to) in [
        ((8.0, 3.5), (7.6, 1.8), (5.9, 2.0)),
        ((5.9, 2.0), (3.6, 1.7), (3.6, 4.0)),
        ((3.6, 4.0), (1.5, 4.3), (2.2, 6.7)),
        ((2.2, 6.7), (1.0, 8.5), (2.8, 9.5)),
        ((2.8, 9.5), (2.6, 11.5), (4.2, 11.8)),
        ((4.2, 11.8), (4.5, 14.0), (6.1, 13.8)),
        ((6.1, 13.8), (8.0, 14.0), (8.0, 12.3)),
    ] {
        left.extend(quad(from, control, to).into_iter().skip(1));
    }
    let mut outline = left.clone();
    outline.extend(left.into_iter().rev().skip(1).map(|(x, y)| (16.0 - x, y)));
    if pulse > 0.001 {
        let mut halo = Pen {
            color: color.gamma_multiply(0.18 * pulse),
            width: d.width * 0.6,
            scale: d.scale * 1.07,
            ..d
        };
        halo.origin = rect.center() - Vec2::splat(8.0 * halo.scale);
        halo.curve(&outline, true);
    }
    d.curve(&outline, true);
    d.curve(&[(8.0, 3.5), (8.0, 12.3)], false);
    let folds = Pen {
        color: color.gamma_multiply(0.65 + 0.35 * pulse),
        width: d.width * 0.85,
        ..d
    };
    for mirrored in [false, true] {
        for (from, control, to) in [
            ((5.1, 3.9), (6.9, 4.0), (6.3, 5.7)),
            ((6.3, 5.7), (5.8, 6.4), (4.7, 6.1)),
            ((2.6, 7.2), (4.4, 6.8), (4.8, 8.8)),
            ((4.8, 8.8), (6.6, 8.3), (6.4, 10.3)),
            ((4.2, 11.8), (3.7, 10.4), (4.8, 9.9)),
        ] {
            let points: Vec<Pt> = quad(from, control, to)
                .into_iter()
                .map(|(x, y)| (if mirrored { 16.0 - x } else { x }, y))
                .collect();
            folds.curve(&points, false);
        }
    }
}

/// Slides text from the opposite alignment into place, or stretches it to justify.
pub(crate) fn draw_alignment(p: &Painter, rect: Rect, color: Color32, icon: Icon, progress: f32) {
    let d = Pen::new(p, rect, color, Color32::TRANSPARENT);
    let progress = progress.clamp(0.0, 1.0);
    for (row, plain_width) in [9.5, 12.0, 7.0].into_iter().enumerate() {
        let amount =
            egui::emath::ease_in_ease_out(((progress - row as f32 * 0.08) / 0.84).clamp(0.0, 1.0));
        let source_x = if icon == Icon::AlignLeft {
            14.0 - plain_width
        } else {
            2.0
        };
        let target_x = match icon {
            Icon::AlignRight => 14.0 - plain_width,
            Icon::AlignCenter => 8.0 - plain_width * 0.5,
            _ => 2.0,
        };
        let target_width = if icon == Icon::AlignJustify {
            12.0
        } else {
            plain_width
        };
        let x = source_x + (target_x - source_x) * amount;
        let width = plain_width + (target_width - plain_width) * amount;
        let from = d.at((x, 2.5 + row as f32 * 2.8));
        let to = d.at((x + width, 2.5 + row as f32 * 2.8));
        // Only the moving endpoints are unsnapped; horizontal strokes stay crisp.
        let y = d.snap(from.y);
        d.stroke_px(vec![Pos2::new(from.x, y), Pos2::new(to.x, y)], false, color);
    }
    let arrow = |from: Pt, tip: Pt| {
        d.line(from, tip);
        let back = if tip.0 > from.0 { -2.0 } else { 2.0 };
        d.head(
            tip,
            (tip.0 + back, tip.1 - 1.8),
            (tip.0 + back, tip.1 + 1.8),
        );
    };
    match icon {
        Icon::AlignLeft => arrow((7.8, 12.3), (2.2, 12.3)),
        Icon::AlignRight => arrow((8.2, 12.3), (13.8, 12.3)),
        Icon::AlignCenter => {
            arrow((2.2, 12.3), (6.7, 12.3));
            arrow((13.8, 12.3), (9.3, 12.3));
        }
        _ => {
            arrow((8.0, 12.3), (2.2, 12.3));
            arrow((8.0, 12.3), (13.8, 12.3));
        }
    }
}

/// Keeps Ab fixed while revealing the spelling underline from left to right.
pub(crate) fn draw_proofreading(p: &Painter, rect: Rect, color: Color32, progress: f32) {
    let d = Pen::new(p, rect, color, Color32::TRANSPARENT);
    d.path(&[(1.5, 9.5), (4.6, 2.0), (7.7, 9.5)], 0.2, false);
    d.line((2.6, 6.8), (6.6, 6.8));
    d.line((9.8, 2.0), (9.8, 9.5));
    let mut bowl = quad((9.8, 6.0), (10.5, 4.7), (12.1, 4.7));
    bowl.extend(
        quad((12.1, 4.7), (14.5, 4.7), (14.5, 7.1))
            .into_iter()
            .skip(1),
    );
    bowl.extend(
        quad((14.5, 7.1), (14.5, 9.5), (12.1, 9.5))
            .into_iter()
            .skip(1),
    );
    bowl.extend(
        quad((12.1, 9.5), (10.5, 9.5), (9.8, 8.2))
            .into_iter()
            .skip(1),
    );
    d.curve(&bowl, false);

    let progress = progress.clamp(0.0, 1.0);
    if progress <= 0.0 {
        return;
    }
    let underline = [
        (1.5, 13.7),
        (3.6, 11.8),
        (5.7, 13.7),
        (7.8, 11.8),
        (9.9, 13.7),
        (12.0, 11.8),
        (14.3, 13.7),
    ];
    let points: Vec<Pos2> = underline.iter().map(|&point| d.snapped(point)).collect();
    let points = soften(&points, 0.3 * d.scale, false);
    let right = egui::lerp(points[0].x..=points[points.len() - 1].x, progress);
    let mut visible = vec![points[0]];
    for edge in points.windows(2) {
        if edge[1].x <= right {
            visible.push(edge[1]);
        } else {
            let fraction = (right - edge[0].x) / (edge[1].x - edge[0].x);
            visible.push(edge[0].lerp(edge[1], fraction));
            break;
        }
    }
    // The moving pen tip stays off the pixel grid for smooth, round-ended drawing.
    d.stroke_px(visible, false, color);
}

pub(crate) const WRITER_PREFERENCES_ANIMATION_SECONDS: f32 = 1.75;

/// The nib follows a connected cursive “hi”, then lifts to dot the i.
pub(crate) fn draw_writer_preferences(
    p: &Painter,
    rect: Rect,
    color: Color32,
    writing: Option<f32>,
) {
    let d = Pen::new(p, rect, color, Color32::TRANSPARENT);
    let Some(elapsed) = writing else {
        draw_dip_pen(&d);
        return;
    };
    let elapsed = elapsed.max(0.0);
    let settle = egui::emath::ease_in_ease_out((elapsed / 0.18).clamp(0.0, 1.0));
    let progress = ((elapsed - 0.18) / 1.3).clamp(0.0, 1.0);
    let start = (0.8, 13.9);
    let mut cursive = vec![d.at(start)];
    let mut from = start;
    for (control, to) in [
        ((2.4, 12.5), (3.2, 10.0)),
        ((3.7, 8.0), (2.7, 8.7)),
        ((1.7, 9.4), (1.7, 14.0)),
        ((2.7, 11.1), (3.8, 11.5)),
        ((4.6, 11.8), (4.0, 13.2)),
        ((3.5, 14.6), (4.6, 14.0)),
        ((5.2, 13.7), (6.2, 11.6)),
        ((5.4, 14.0), (6.3, 14.0)),
        ((7.4, 14.1), (8.4, 12.9)),
    ] {
        cursive.extend(
            quad(from, control, to)
                .into_iter()
                .skip(1)
                .map(|pt| d.at(pt)),
        );
        from = to;
    }

    // Reveal by distance along the curves so the pen neither cuts across loops nor jumps.
    let length: f32 = cursive
        .windows(2)
        .map(|edge| edge[0].distance(edge[1]))
        .sum();
    let mut remaining = length * progress;
    let mut visible = vec![cursive[0]];
    for edge in cursive.windows(2) {
        let segment = edge[0].distance(edge[1]);
        if remaining >= segment {
            visible.push(edge[1]);
            remaining -= segment;
        } else {
            visible.push(edge[0].lerp(edge[1], remaining / segment.max(f32::EPSILON)));
            break;
        }
    }
    let tip = visible.last().copied().unwrap_or(cursive[0]);
    let ink = Pen {
        width: d.width * 0.6,
        ..d
    };
    if progress > 0.0 {
        ink.stroke_px(visible, false, color);
    }
    let dot = d.at((6.4, 10.1));
    let lift = egui::emath::ease_in_ease_out(((elapsed - 1.48) / 0.18).clamp(0.0, 1.0));
    let dot_progress = ((elapsed - 1.66) / 0.09).clamp(0.0, 1.0);
    if dot_progress > 0.0 {
        d.paint_ink(Shape::circle_filled(
            dot,
            0.6 * d.scale * dot_progress,
            color,
        ));
    }

    let tip = d.at((1.6, 14.4)).lerp(tip.lerp(dot, lift), settle);
    let mut pen = Pen {
        scale: d.scale * egui::lerp(1.0..=0.5, settle),
        width: d.width * egui::lerp(1.0..=0.72, settle),
        ..d
    };
    pen.origin = tip - Vec2::new(1.6, 14.4) * pen.scale;
    draw_dip_pen(&pen);
}

fn draw_dip_pen(d: &Pen<'_>) {
    // Free-form geometry keeps the moving nib smooth between physical pixels.
    d.curve(&[(6.7, 7.1), (13.5, 1.2), (14.6, 2.3), (8.9, 9.3)], true);
    d.curve(
        &[(1.6, 14.4), (3.4, 8.8), (6.7, 7.1), (8.9, 9.3), (7.2, 12.6)],
        true,
    );
    let detail = Pen {
        width: d.width * 0.7,
        ..*d
    };
    detail.dot((5.5, 10.5), 0.7);
    detail.curve(&[(1.6, 14.4), (5.5, 10.5)], false);
}

pub(crate) fn draw(p: &Painter, rect: Rect, icon: Icon, color: Color32, background: Color32) {
    let d = Pen::new(p, rect, color, background);
    match icon {
        Icon::CueAdd => {
            d.path(
                &[
                    (8.0, 13.0),
                    (2.0, 13.0),
                    (2.0, 3.0),
                    (14.0, 3.0),
                    (14.0, 7.0),
                ],
                1.0,
                false,
            );
            d.line((4.5, 6.0), (11.5, 6.0));
            d.line((4.5, 9.0), (7.0, 9.0));
            d.line((12.0, 9.0), (12.0, 15.0));
            d.line((9.0, 12.0), (15.0, 12.0));
        }
        Icon::CueDuplicate => {
            d.path(
                &[
                    (10.5, 3.5),
                    (10.5, 1.5),
                    (1.5, 1.5),
                    (1.5, 10.5),
                    (3.5, 10.5),
                ],
                0.7,
                false,
            );
            d.rrect(5.0, 5.0, 9.5, 9.5, 1.0);
            d.line((7.0, 8.5), (12.5, 8.5));
            d.line((7.0, 11.0), (11.0, 11.0));
        }
        Icon::CueSplit => {
            d.rrect(1.0, 4.0, 5.0, 8.0, 0.8);
            d.rrect(10.0, 4.0, 5.0, 8.0, 0.8);
            for y in [1.0, 5.0, 9.0, 13.0] {
                d.line((8.0, y), (8.0, y + 2.0));
            }
        }
        Icon::CueMerge => {
            d.rrect(1.5, 1.5, 5.0, 4.5, 0.6);
            d.rrect(9.5, 1.5, 5.0, 4.5, 0.6);
            d.path(&[(4.0, 7.5), (8.0, 10.0), (12.0, 7.5)], 0.4, false);
            d.rrect(2.0, 11.5, 12.0, 3.0, 0.6);
        }
        Icon::CueOrder => {
            for (y, width) in [(3.0, 3.0), (8.0, 5.5), (13.0, 8.0)] {
                d.line((2.0, y), (2.0 + width, y));
            }
            d.line((13.0, 2.0), (13.0, 12.0));
            d.head((13.0, 14.0), (10.5, 10.5), (15.0, 10.5));
        }
        Icon::CueFixOverlaps => {
            d.rrect(1.5, 2.5, 6.0, 4.0, 0.6);
            d.rrect(8.5, 8.0, 6.0, 4.0, 0.6);
            d.line((8.0, 1.0), (8.0, 6.5));
            d.path(&[(2.5, 11.5), (4.5, 13.5), (7.0, 10.5)], 0.3, false);
        }
        Icon::CueEarlier | Icon::CueLater | Icon::CuesEarlier | Icon::CuesLater => {
            let all = matches!(icon, Icon::CuesEarlier | Icon::CuesLater);
            let later = matches!(icon, Icon::CueLater | Icon::CuesLater);
            d.rrect(2.0, 2.0, 12.0, 3.5, 0.6);
            if all {
                d.rrect(4.0, 7.0, 10.0, 3.0, 0.6);
            }
            let y = if all { 13.5 } else { 11.0 };
            let (tip, tail, arms) = if later {
                (14.0, 2.0, 11.0)
            } else {
                (2.0, 14.0, 5.0)
            };
            d.line((tail, y), (tip, y));
            d.head((tip, y), (arms, y - 2.0), (arms, y + 2.0));
        }
        Icon::Pen => {
            d.path(
                &[
                    (3.0, 12.5),
                    (5.0, 5.0),
                    (12.5, 2.5),
                    (13.0, 10.0),
                    (6.5, 14.0),
                ],
                0.3,
                true,
            );
            d.line((3.0, 12.5), (8.5, 7.0));
            d.ring((9.0, 6.5), 1.2);
        }
        Icon::Nodes => {
            d.curve(&[(2.0, 12.0), (5.0, 3.0), (11.0, 13.0), (14.0, 4.0)], false);
            d.rrect(1.0, 11.0, 2.0, 2.0, 0.0);
            d.rrect(13.0, 3.0, 2.0, 2.0, 0.0);
            d.line((2.0, 12.0), (5.0, 3.0));
            d.dot((5.0, 3.0), 1.0);
        }
        Icon::Select => {
            d.path(
                &[
                    (3.0, 1.5),
                    (3.0, 13.0),
                    (6.3, 10.0),
                    (8.5, 14.0),
                    (10.5, 13.0),
                    (8.4, 9.2),
                    (12.5, 9.0),
                ],
                0.2,
                true,
            );
        }
        Icon::Pencil => {
            d.path(
                &[
                    (2.0, 14.0),
                    (3.0, 9.7),
                    (10.8, 2.0),
                    (14.0, 5.2),
                    (6.3, 13.0),
                ],
                0.3,
                true,
            );
            d.line((9.0, 3.8), (12.2, 7.0));
            d.line((3.0, 9.7), (6.3, 13.0));
        }
        Icon::Line => d.line((2.5, 13.5), (13.5, 2.5)),
        Icon::Arrow => {
            d.line((2.5, 13.5), (13.0, 3.0));
            d.path(&[(6.5, 3.0), (13.0, 3.0), (13.0, 9.5)], 0.3, false);
        }
        Icon::Rectangle => d.rrect(2.0, 3.0, 12.0, 10.0, 0.5),
        Icon::Ellipse => {
            let points: Vec<Pt> = (0..32)
                .map(|index| {
                    let angle = TAU * index as f32 / 32.0;
                    (8.0 + 6.0 * angle.cos(), 8.0 + 4.5 * angle.sin())
                })
                .collect();
            d.path(&points, 0.0, true);
        }
        Icon::Eraser => {
            d.path(
                &[
                    (2.0, 9.5),
                    (8.5, 3.0),
                    (14.0, 8.5),
                    (8.5, 14.0),
                    (6.5, 14.0),
                ],
                0.4,
                true,
            );
            d.line((5.0, 6.5), (10.5, 12.0));
            d.line((8.5, 14.0), (14.0, 14.0));
        }
        Icon::Delete => {
            d.rrect(4.0, 5.0, 8.0, 9.0, 0.7);
            d.line((2.5, 4.0), (13.5, 4.0));
            d.path(
                &[(6.0, 3.5), (6.0, 2.0), (10.0, 2.0), (10.0, 3.5)],
                0.4,
                false,
            );
            d.line((6.5, 7.0), (6.5, 12.0));
            d.line((9.5, 7.0), (9.5, 12.0));
        }
        Icon::Brain => draw_brain(p, rect, color, 0.0),
        Icon::WriterPreferences => draw_writer_preferences(p, rect, color, None),
        Icon::AlignLeft | Icon::AlignCenter | Icon::AlignRight | Icon::AlignJustify => {
            draw_alignment(p, rect, color, icon, 1.0);
        }
        Icon::ElementSceneHeading | Icon::Image => {
            d.rrect(1.5, 2.5, 13.0, 11.0, 1.8);
            d.dot((11.0, 6.2), 1.25);
            d.path(
                &[
                    (2.5, 12.0),
                    (6.0, 8.2),
                    (8.6, 10.8),
                    (10.4, 9.2),
                    (13.5, 12.0),
                ],
                0.6,
                false,
            );
        }
        Icon::ElementAction => {
            d.line((2.5, 4.0), (13.5, 4.0));
            d.line((2.5, 8.0), (10.0, 8.0));
            d.line((2.5, 12.0), (12.0, 12.0));
        }
        Icon::ElementCharacter => {
            d.ring((8.0, 5.2), 2.6);
            d.curve(&arc((8.0, 14.2), 5.2, PI, TAU), false);
        }
        Icon::ElementDialogue => {
            d.path(
                &[
                    (2.0, 3.0),
                    (14.0, 3.0),
                    (14.0, 11.0),
                    (9.5, 11.0),
                    (6.0, 14.0),
                    (6.0, 11.0),
                    (2.0, 11.0),
                ],
                1.6,
                true,
            );
            d.line((5.0, 6.0), (11.0, 6.0));
            d.line((5.0, 8.4), (9.0, 8.4));
        }
        Icon::ElementParenthetical => {
            d.curve(&quad((6.8, 1.8), (2.2, 8.0), (6.8, 14.2)), false);
            d.curve(&quad((9.2, 1.8), (13.8, 8.0), (9.2, 14.2)), false);
        }
        Icon::ElementTransition => {
            d.line((2.0, 8.0), (13.5, 8.0));
            d.head((13.5, 8.0), (9.8, 4.3), (9.8, 11.7));
        }
        Icon::ElementShot => {
            d.rrect(1.5, 4.5, 9.5, 8.0, 1.8);
            d.ring((6.25, 8.5), 2.2);
            d.path(
                &[(11.0, 7.4), (14.5, 5.4), (14.5, 11.6), (11.0, 9.6)],
                0.6,
                true,
            );
        }
        Icon::ElementGeneral | Icon::OutlineList => {
            d.bullets(2.8, &[4.0, 8.0, 12.0], 6.2, 14.0);
        }
        Icon::ElementCentered => {
            d.line((3.5, 4.0), (12.5, 4.0));
            d.line((2.0, 8.0), (14.0, 8.0));
            d.line((4.5, 12.0), (11.5, 12.0));
        }
        Icon::ElementLyrics => {
            d.line((10.6, 2.5), (10.6, 11.4));
            d.curve(&quad((10.6, 2.5), (11.2, 6.2), (13.8, 6.8)), false);
            d.ring((8.2, 11.8), 2.3);
        }
        Icon::Soundscapes => {
            d.path(
                &[
                    (2.0, 6.0),
                    (5.0, 6.0),
                    (9.0, 3.0),
                    (9.0, 13.0),
                    (5.0, 10.0),
                    (2.0, 10.0),
                ],
                0.45,
                true,
            );
            d.curve(&quad((11.5, 5.0), (15.0, 8.0), (11.5, 11.0)), false);
        }
        Icon::SoundscapeRain => {
            let cloud = [
                (3.2, 8.6),
                (3.0, 6.4),
                (5.2, 4.2),
                (8.0, 2.8),
                (11.2, 4.2),
                (13.4, 6.2),
                (13.0, 8.6),
            ];
            d.path(&cloud, 1.8, false);
            d.line((3.2, 8.6), (13.0, 8.6));
            d.line((5.0, 10.4), (4.2, 13.6));
            d.line((8.2, 10.4), (7.4, 13.6));
            d.line((11.4, 10.4), (10.6, 13.6));
        }
        Icon::SoundscapeCafe => {
            d.path(
                &[
                    (3.2, 6.5),
                    (3.2, 11.2),
                    (5.5, 13.6),
                    (9.5, 13.6),
                    (11.8, 11.2),
                    (11.8, 6.5),
                ],
                1.2,
                true,
            );
            d.path(
                &[(11.8, 7.8), (14.2, 7.8), (14.2, 11.4), (10.8, 11.4)],
                1.0,
                false,
            );
            d.curve(&quad((5.6, 4.6), (6.6, 3.2), (5.6, 1.8)), false);
            d.curve(&quad((8.6, 4.6), (9.6, 3.2), (8.6, 1.8)), false);
        }
        Icon::SoundscapeFire => {
            let flame = [
                (8.0, 1.8),
                (9.6, 4.2),
                (12.5, 7.6),
                (13.2, 11.0),
                (11.4, 13.8),
                (8.0, 14.2),
                (4.6, 13.8),
                (2.8, 11.0),
                (3.5, 7.6),
                (6.4, 4.2),
            ];
            d.path(&flame, 2.2, true);
            let inner = [
                (8.0, 7.5),
                (9.6, 9.8),
                (9.2, 12.4),
                (8.0, 13.0),
                (6.8, 12.4),
                (6.4, 9.8),
            ];
            d.path(&inner, 1.0, true);
        }
        Icon::SoundscapeThunder => {
            let bolt = [
                (9.5, 1.8),
                (4.2, 8.2),
                (8.2, 8.2),
                (6.5, 14.2),
                (12.0, 7.4),
                (8.0, 7.4),
            ];
            d.fill(&bolt, 0.4, d.color);
            d.path(&bolt, 0.4, true);
        }
        Icon::SoundscapeWind => {
            d.line((2.0, 4.6), (9.8, 4.6));
            d.curve(&arc((9.8, 3.2), 1.4, FRAC_PI_2, -PI), false);
            d.line((1.6, 8.2), (12.4, 8.2));
            d.curve(&arc((12.4, 9.6), 1.4, -FRAC_PI_2, PI), false);
            d.line((3.2, 12.0), (8.6, 12.0));
            d.curve(&arc((8.6, 10.6), 1.4, FRAC_PI_2, 0.0), false);
        }
        Icon::Open => draw_open_folder(p, rect, color, background, 1.0),
        Icon::ProjectFile => {
            d.path(
                &[
                    (1.5, 12.5),
                    (1.5, 4.0),
                    (4.7, 4.0),
                    (6.5, 5.8),
                    (12.5, 5.8),
                    (12.5, 12.5),
                ],
                0.9,
                true,
            );
            let page = [
                (7.0, 2.0),
                (11.0, 2.0),
                (14.5, 5.5),
                (14.5, 14.0),
                (7.0, 14.0),
            ];
            d.fill(&page, 0.7, d.bg);
            d.path(&page, 0.7, true);
            d.path(&[(11.0, 2.0), (11.0, 5.5), (14.5, 5.5)], 0.4, false);
            d.line((9.4, 8.6), (12.1, 8.6));
            d.line((9.4, 11.0), (11.6, 11.0));
        }
        Icon::PageView => {
            d.rrect(3.0, 1.5, 10.0, 13.0, 1.6);
            d.line((5.5, 5.2), (10.5, 5.2));
            d.line((5.5, 8.0), (10.5, 8.0));
            d.line((5.5, 10.8), (8.5, 10.8));
        }
        Icon::ScriptPage => {
            d.path(
                &[
                    (3.0, 1.8),
                    (9.6, 1.8),
                    (13.0, 5.2),
                    (13.0, 14.2),
                    (3.0, 14.2),
                ],
                1.4,
                true,
            );
            d.path(&[(9.6, 1.8), (9.6, 5.2), (13.0, 5.2)], 0.6, false);
            let soft = d.soft(0.4);
            d.path_in(&[(5.5, 8.4), (10.5, 8.4)], 0.0, false, soft);
            d.path_in(&[(7.0, 10.4), (10.0, 10.4)], 0.0, false, soft);
            d.path_in(&[(5.5, 12.2), (9.0, 12.2)], 0.0, false, soft);
        }
        Icon::BookOpen => {
            d.path(
                &[
                    (8.0, 4.0),
                    (5.8, 2.8),
                    (1.5, 2.8),
                    (1.5, 12.2),
                    (5.8, 12.2),
                    (8.0, 13.5),
                    (10.2, 12.2),
                    (14.5, 12.2),
                    (14.5, 2.8),
                    (10.2, 2.8),
                ],
                0.65,
                true,
            );
            d.line((8.0, 4.0), (8.0, 13.5));
            let soft = d.soft(0.35);
            for x in [3.7, 10.2] {
                for y in [6.3, 8.7] {
                    d.path_in(&[(x, y), (x + 2.1, y)], 0.0, false, soft);
                }
            }
        }
        Icon::NamesDatabase => {
            d.rrect(1.5, 2.5, 13.0, 11.0, 1.5);
            d.ring((5.3, 6.1), 1.3);
            d.curve(&quad((3.3, 10.8), (5.3, 7.5), (7.3, 10.8)), false);
            d.line((9.5, 6.5), (12.5, 6.5));
            d.line((9.5, 9.5), (11.5, 9.5));
        }
        Icon::Television => {
            d.path(&[(5.4, 1.5), (8.0, 4.4), (10.6, 1.5)], 0.25, false);
            d.rrect(1.5, 4.4, 13.0, 9.7, 1.7);
            d.rrect(3.5, 6.5, 7.1, 5.5, 0.85);
            d.dot((12.5, 7.8), 0.55);
            d.dot((12.5, 10.7), 0.55);
        }
        Icon::Export | Icon::Import => {
            let (tip, arms) = if icon == Icon::Import {
                (9.5, 6.3)
            } else {
                (1.8, 5.0)
            };
            d.line((8.0, 9.5), (8.0, 1.8));
            d.head((8.0, tip), (4.8, arms), (11.2, arms));
            d.path(
                &[(3.0, 8.0), (3.0, 13.5), (13.0, 13.5), (13.0, 8.0)],
                1.2,
                false,
            );
        }
        Icon::SceneMapping => {
            d.rrect(1.5, 2.0, 5.0, 3.6, 1.0);
            d.rrect(9.5, 6.2, 5.0, 3.6, 1.0);
            d.rrect(1.5, 10.4, 5.0, 3.6, 1.0);
            d.path(&[(6.5, 3.8), (12.0, 3.8), (12.0, 6.2)], 1.0, false);
            d.path(&[(12.0, 9.8), (12.0, 12.2), (6.5, 12.2)], 1.0, false);
        }
        Icon::Print => draw_print(p, rect, color, background, 1.0),
        Icon::DualDialogue | Icon::Collaboration => {
            d.path(
                &[
                    (1.5, 2.0),
                    (9.5, 2.0),
                    (9.5, 7.5),
                    (5.0, 7.5),
                    (3.0, 9.5),
                    (3.0, 7.5),
                    (1.5, 7.5),
                ],
                1.2,
                true,
            );
            d.fill(
                &[(7.0, 5.5), (14.5, 5.5), (14.5, 11.0), (7.0, 11.0)],
                1.0,
                d.bg,
            );
            d.fill(&[(11.0, 10.5), (13.0, 10.5), (13.0, 13.0)], 0.0, d.bg);
            d.path(
                &[
                    (7.0, 5.5),
                    (14.5, 5.5),
                    (14.5, 11.0),
                    (13.0, 11.0),
                    (13.0, 13.2),
                    (10.8, 11.0),
                    (7.0, 11.0),
                ],
                1.2,
                true,
            );
        }
        Icon::Split => {
            d.rrect(1.5, 2.5, 13.0, 11.0, 1.6);
            d.line((8.0, 2.5), (8.0, 13.5));
        }
        Icon::SplitHorizontal => {
            d.rrect(1.5, 2.5, 13.0, 11.0, 1.6);
            d.line((1.5, 8.0), (14.5, 8.0));
        }
        Icon::Views => draw_views(p, rect, color, 0.0),
        Icon::Board => {
            d.rrect(1.5, 2.5, 3.6, 9.0, 0.9);
            d.rrect(6.2, 2.5, 3.6, 6.0, 0.9);
            d.rrect(10.9, 2.5, 3.6, 11.0, 0.9);
        }
        Icon::Title => {
            d.rrect(3.0, 1.5, 10.0, 13.0, 1.6);
            d.rrect_filled(5.2, 4.2, 5.6, 2.2, 0.5, d.color);
            d.line((5.5, 9.6), (10.5, 9.6));
            d.line((6.5, 12.0), (9.5, 12.0));
        }
        Icon::Stats => {
            d.rrect(2.0, 8.0, 3.0, 5.5, 0.9);
            d.rrect(6.5, 2.5, 3.0, 11.0, 0.9);
            d.rrect(11.0, 5.5, 3.0, 8.0, 0.9);
        }
        Icon::Eye => draw_eye(p, rect, color, 1.0),
        Icon::Feedback => {
            d.ring((8.0, 8.0), 6.6);
            let star: Vec<Pt> = (0..10)
                .map(|i| {
                    let a = i as f32 * PI / 5.0 - FRAC_PI_2;
                    let r = if i % 2 == 0 { 4.1 } else { 1.8 };
                    (8.0 + a.cos() * r, 8.3 + a.sin() * r)
                })
                .collect();
            d.curve(&star, true);
        }
        Icon::Timer => draw_timer(p, rect, color, 0.0),
        Icon::Microphone => {
            d.rrect(5.5, 1.5, 5.0, 8.0, 2.5);
            d.curve(&arc((8.0, 8.0), 5.0, 0.0, PI), false);
            d.line((8.0, 13.0), (8.0, 14.8));
            d.line((5.5, 14.8), (10.5, 14.8));
        }
        Icon::Focus => {
            d.ring((8.0, 8.0), 4.8);
            d.dot((8.0, 8.0), 1.3);
            d.line((8.0, 1.5), (8.0, 3.4));
            d.line((8.0, 12.6), (8.0, 14.5));
            d.line((1.5, 8.0), (3.4, 8.0));
            d.line((12.6, 8.0), (14.5, 8.0));
        }
        Icon::Moon => {
            let (outer, inner) = crescent((8.0, 8.4), 5.8, (11.4, 5.4), 5.0);
            let mut edge = outer;
            edge.extend(inner.into_iter().rev());
            d.curve(&edge, true);
        }
        Icon::AppearanceMixed => {
            let half = arc((8.0, 8.0), 5.8, FRAC_PI_2, FRAC_PI_2 + PI);
            d.fill_px(half.into_iter().map(|pt| d.at(pt)).collect(), d.color);
            d.ring((8.0, 8.0), 5.8);
        }
        Icon::Save => draw_floppy(&d),
        Icon::Find => draw_find(p, rect, color, 0.0),
        Icon::Proofreading => draw_proofreading(p, rect, color, 1.0),
        Icon::Cards => {
            let soft = d.soft(0.45);
            d.path_in(&Pen::rect_pts(1.5, 1.5, 9.0, 9.5), 1.2, true, soft);
            d.rrect_opaque(5.5, 5.0, 9.0, 9.5, 1.2);
        }
        Icon::SlideBeat => {
            d.line((3.5, 2.0), (3.5, 14.0));
            d.path(
                &[
                    (3.5, 3.0),
                    (13.0, 3.0),
                    (10.7, 6.6),
                    (13.0, 10.2),
                    (3.5, 10.2),
                ],
                0.6,
                false,
            );
        }
        Icon::SlideSorter => {
            for x in [1.5, 8.7] {
                for y in [3.1, 8.5] {
                    d.rrect(x, y, 5.8, 4.4, 0.7);
                }
            }
        }
        Icon::Present => {
            d.rrect(1.5, 3.0, 13.0, 10.0, 1.3);
            d.fill(&[(6.5, 5.6), (10.5, 8.0), (6.5, 10.4)], 0.35, d.color);
        }
        Icon::Undo | Icon::Redo => draw_history(p, rect, color, icon == Icon::Redo, 0.0),
        Icon::Documents => {
            d.path(
                &[(5.0, 1.5), (10.2, 1.5), (13.5, 4.8), (13.5, 11.0)],
                1.2,
                false,
            );
            let page = [
                (2.5, 4.0),
                (7.6, 4.0),
                (11.0, 7.4),
                (11.0, 14.5),
                (2.5, 14.5),
            ];
            d.fill(&page, 1.0, d.bg);
            d.path(&page, 1.2, true);
            d.path(&[(7.6, 4.0), (7.6, 7.4), (11.0, 7.4)], 0.5, false);
            let soft = d.soft(0.4);
            d.path_in(&[(4.8, 10.2), (8.7, 10.2)], 0.0, false, soft);
            d.path_in(&[(4.8, 12.3), (7.7, 12.3)], 0.0, false, soft);
        }
        Icon::Home => {
            d.fill(
                &[
                    (3.5, 6.6),
                    (8.0, 2.4),
                    (12.5, 6.6),
                    (12.5, 13.5),
                    (3.5, 13.5),
                ],
                0.0,
                d.bg,
            );
            d.path(&[(1.5, 8.0), (8.0, 2.2), (14.5, 8.0)], 0.8, false);
            d.path(
                &[(3.5, 6.6), (3.5, 13.5), (12.5, 13.5), (12.5, 6.6)],
                1.0,
                false,
            );
            d.path(
                &[(6.5, 13.5), (6.5, 9.6), (9.5, 9.6), (9.5, 13.5)],
                0.6,
                false,
            );
        }
        Icon::Plus => {
            d.line((8.0, 3.2), (8.0, 12.8));
            d.line((3.2, 8.0), (12.8, 8.0));
        }
        Icon::Close => {
            d.line((4.0, 4.0), (12.0, 12.0));
            d.line((12.0, 4.0), (4.0, 12.0));
        }
        Icon::CloseCircle => {
            d.ring((8.0, 8.0), 6.2);
            d.line((4.8, 4.8), (11.2, 11.2));
            d.line((11.2, 4.8), (4.8, 11.2));
        }
        Icon::Sun => {
            d.ring((8.0, 8.0), 2.9);
            for i in 0..8 {
                let a = i as f32 * TAU / 8.0;
                d.line(
                    (8.0 + 4.9 * a.cos(), 8.0 + 4.9 * a.sin()),
                    (8.0 + 6.6 * a.cos(), 8.0 + 6.6 * a.sin()),
                );
            }
        }
        Icon::Inspector => {
            d.rrect_filled(10.0, 2.5, 4.5, 11.0, 0.0, d.soft(0.72));
            d.rrect(1.5, 2.5, 13.0, 11.0, 1.6);
            d.line((10.0, 2.5), (10.0, 13.5));
        }
        Icon::Fit => {
            d.path(&[(2.0, 6.0), (2.0, 2.0), (6.0, 2.0)], 0.8, false);
            d.path(&[(10.0, 2.0), (14.0, 2.0), (14.0, 6.0)], 0.8, false);
            d.path(&[(2.0, 10.0), (2.0, 14.0), (6.0, 14.0)], 0.8, false);
            d.path(&[(10.0, 14.0), (14.0, 14.0), (14.0, 10.0)], 0.8, false);
        }
        Icon::Ruler => {
            d.rrect(1.5, 4.0, 13.0, 8.0, 1.0);
            d.line((4.0, 4.5), (4.0, 8.0));
            d.line((6.4, 4.5), (6.4, 6.6));
            d.line((8.8, 4.5), (8.8, 8.0));
            d.line((11.2, 4.5), (11.2, 6.6));
        }
        Icon::Lock | Icon::Unlock => {
            let right_end = if icon == Icon::Lock { 7.0 } else { 4.2 };
            let mut shackle: Vec<Pt> = vec![(5.3, 7.0), (5.3, 5.0)];
            shackle.extend(arc((8.0, 5.0), 2.7, PI, TAU));
            shackle.push((10.7, right_end));
            d.curve(&shackle, false);
            d.rrect_opaque(3.0, 7.0, 10.0, 7.5, 1.6);
            d.dot((8.0, 10.2), 1.0);
            d.line((8.0, 10.4), (8.0, 12.0));
        }
        Icon::PopOut => {
            d.path(
                &[
                    (7.5, 3.0),
                    (2.5, 3.0),
                    (2.5, 13.5),
                    (13.0, 13.5),
                    (13.0, 8.5),
                ],
                1.2,
                false,
            );
            d.line((7.5, 8.5), (13.5, 2.5));
            d.head((13.5, 2.5), (9.5, 2.5), (13.5, 6.5));
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn render(icon: Icon, size: f32, ppp: f32) -> (Rect, Vec<Pos2>) {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::splat(size));
        let mut raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(64.0))),
            ..Default::default()
        };
        raw.viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(ppp);
        let mut output = ctx.run_ui(raw, |ui| {
            draw(ui.painter(), rect, icon, Color32::BLACK, Color32::WHITE);
        });
        output.textures_delta.clear();
        let mut points = Vec::new();
        for clipped in ctx.tessellate(output.shapes, output.pixels_per_point) {
            if let egui::epaint::Primitive::Mesh(mesh) = clipped.primitive {
                points.extend(mesh.vertices.iter().map(|v| v.pos));
            }
        }
        (rect, points)
    }

    #[test]
    fn every_icon_draws_inside_its_box_and_fills_it_sensibly() {
        for ppp in [1.0, 2.0] {
            for size in [14.0, 20.0, 22.0] {
                for icon in Icon::ALL {
                    let (rect, points) = render(icon, size, ppp);
                    assert!(!points.is_empty(), "icon {} draws nothing", icon as usize);
                    let bounds = points
                        .iter()
                        .fold(Rect::NOTHING, |r, p| r.union(Rect::from_min_max(*p, *p)));
                    assert!(
                        rect.expand(1.0).contains_rect(bounds),
                        "icon {} at {size}px/{ppp}x overflows: {bounds:?} vs {rect:?}",
                        icon as usize
                    );
                    // Glyphs use most of their box on at least one axis, so the set looks even.
                    assert!(
                        bounds.width().max(bounds.height()) >= size * 0.6,
                        "icon {} is too small: {bounds:?}",
                        icon as usize
                    );
                }
            }
        }
    }

    #[test]
    fn icons_adapt_to_ink_and_are_all_distinct() {
        let mut seen = Vec::new();
        for icon in Icon::ALL {
            let (_, points) = render(icon, 22.0, 2.0);
            let key: Vec<(i32, i32)> = points
                .iter()
                .map(|p| ((p.x * 10.0).round() as i32, (p.y * 10.0).round() as i32))
                .collect();
            // Aliases that intentionally share artwork.
            let aliases = [
                (Icon::Image, Icon::ElementSceneHeading),
                (Icon::DualDialogue, Icon::Collaboration),
                (Icon::OutlineList, Icon::ElementGeneral),
            ];
            if let Some((other, _)) =
                seen.iter()
                    .find(|(other, existing): &&(Icon, Vec<(i32, i32)>)| {
                        *existing == key && *other != icon
                    })
            {
                assert!(
                    aliases
                        .iter()
                        .any(|(a, b)| (*a == icon && b == other) || (*b == icon && a == other)),
                    "icons {} and {} are identical",
                    icon as usize,
                    *other as usize
                );
            }
            seen.push((icon, key));
        }
    }

    #[test]
    fn soften_keeps_endpoints_and_stays_inside_the_polygon() {
        let square = [
            Pos2::new(0.0, 0.0),
            Pos2::new(10.0, 0.0),
            Pos2::new(10.0, 10.0),
            Pos2::new(0.0, 10.0),
        ];
        let rounded = soften(&square, 3.0, true);
        assert!(rounded.len() > square.len());
        let bounds = Rect::from_min_max(Pos2::ZERO, Pos2::new(10.0, 10.0));
        assert!(rounded.iter().all(|p| bounds.expand(0.001).contains(*p)));
        // Corner points are pulled in, so no vertex remains at the sharp corner.
        assert!(!rounded.contains(&Pos2::new(0.0, 0.0)));
        let open = soften(&square[..3], 3.0, false);
        assert_eq!(open.first(), Some(&square[0]));
        assert_eq!(open.last(), Some(&square[2]));
    }

    #[test]
    fn crescent_edges_share_endpoints_and_arc_helpers_sweep_correctly() {
        let (outer, inner) = crescent((8.0, 8.4), 5.8, (11.4, 5.4), 5.0);
        let close = |a: Pt, b: Pt| (a.0 - b.0).hypot(a.1 - b.1) < 1e-3;
        assert!(close(outer[0], inner[0]));
        assert!(close(*outer.last().unwrap(), *inner.last().unwrap()));
        // The outer arc bulges away from the cutting circle (toward the lower left).
        let mid = outer[outer.len() / 2];
        assert!(mid.0 < 8.0 && mid.1 > 8.4);
        let half = arc((0.0, 0.0), 1.0, 0.0, PI);
        assert!(close(half[0], (1.0, 0.0)) && close(*half.last().unwrap(), (-1.0, 0.0)));
    }

    #[test]
    fn stroke_weight_snaps_to_whole_physical_pixels() {
        for ppp in [1.0, 1.25, 1.5, 2.0, 3.0] {
            let ctx = egui::Context::default();
            let mut raw = egui::RawInput::default();
            raw.viewports
                .entry(egui::ViewportId::ROOT)
                .or_default()
                .native_pixels_per_point = Some(ppp);
            let mut output = ctx.run_ui(raw, |ui| {
                let pen = Pen::new(
                    ui.painter(),
                    Rect::from_min_size(Pos2::ZERO, Vec2::splat(22.0)),
                    Color32::BLACK,
                    Color32::WHITE,
                );
                let pixels = pen.width * ppp;
                assert!((pixels - pixels.round()).abs() < 1e-3 && pixels >= 1.0);
                let snapped = pen.snap(3.37) * ppp;
                let odd = pixels.round() as i32 % 2 == 1;
                let frac = snapped - snapped.floor();
                assert!(
                    if odd {
                        (frac - 0.5).abs() < 1e-3
                    } else {
                        frac.abs() < 1e-3
                    },
                    "{ppp}: {snapped}"
                );
            });
            output.textures_delta.clear();
        }
    }

    fn material_meshes(
        size: f32,
        ppp: f32,
        mut paint: impl FnMut(&Painter, Rect),
    ) -> (Rect, Vec<egui::epaint::ClippedPrimitive>) {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::splat(size));
        let mut raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(64.0))),
            ..Default::default()
        };
        raw.viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(ppp);
        let mut output = ctx.run_ui(raw, |ui| paint(ui.painter(), rect));
        output.textures_delta.clear();
        (rect, ctx.tessellate(output.shapes, output.pixels_per_point))
    }

    fn assert_material_meshes(primitives: &[egui::epaint::ClippedPrimitive], max_alpha: u8) {
        for primitive in primitives {
            if let egui::epaint::Primitive::Mesh(mesh) = &primitive.primitive {
                assert!(mesh.is_valid());
                for vertex in &mesh.vertices {
                    assert!(vertex.pos.x.is_finite() && vertex.pos.y.is_finite());
                    assert!(
                        vertex.color.a() <= max_alpha,
                        "bevel made fading ink opaque"
                    );
                }
            }
        }
    }

    #[test]
    fn beveled_icons_and_formatting_preserve_disabled_and_fading_alpha() {
        for ppp in [1.0, 1.25, 2.0] {
            for alpha in [0, 80, 255] {
                let ink = Color32::from_rgba_unmultiplied(67, 124, 201, alpha);
                for icon in Icon::ALL {
                    let (_, meshes) = material_meshes(18.0, ppp, |painter, rect| {
                        draw(painter, rect, icon, ink, Color32::TRANSPARENT);
                    });
                    assert_material_meshes(&meshes, alpha);
                }
                for icon in [
                    FormattingIcon::Bold,
                    FormattingIcon::Italic,
                    FormattingIcon::Underline,
                    FormattingIcon::Uppercase,
                    FormattingIcon::Strikethrough,
                ] {
                    for progress in [0.0, 0.5, 1.0] {
                        let (_, meshes) = material_meshes(22.0, ppp, |painter, rect| {
                            draw_formatting(painter, rect, ink, icon, progress);
                        });
                        assert_material_meshes(&meshes, alpha);
                    }
                }
                for symbol in [
                    Symbol::Minus,
                    Symbol::ChevronDown,
                    Symbol::ChevronUp,
                    Symbol::ChevronLeft,
                    Symbol::ChevronRight,
                    Symbol::DoubleArrow,
                    Symbol::ArrowLeft,
                    Symbol::ArrowRight,
                    Symbol::Keyboard,
                    Symbol::Quotes,
                    Symbol::Replacements,
                    Symbol::Cursor,
                ] {
                    let (_, meshes) = material_meshes(18.0, ppp, |painter, rect| {
                        draw_symbol(painter, rect, symbol, ink);
                    });
                    assert_material_meshes(&meshes, alpha);
                }
            }
        }
    }

    fn material_color_at(primitives: &[egui::epaint::ClippedPrimitive], point: Pos2) -> Color32 {
        let mut color = [0.0_f32; 4];
        let cross = |a: Vec2, b: Vec2| a.x * b.y - a.y * b.x;
        for primitive in primitives {
            if !primitive.clip_rect.contains(point) {
                continue;
            }
            let egui::epaint::Primitive::Mesh(mesh) = &primitive.primitive else {
                continue;
            };
            for triangle in mesh.indices.chunks_exact(3) {
                let [a, b, c] = [triangle[0], triangle[1], triangle[2]]
                    .map(|index| mesh.vertices[index as usize]);
                let area = cross(b.pos - a.pos, c.pos - a.pos);
                if area.abs() < 1e-6 {
                    continue;
                }
                let wa = cross(b.pos - point, c.pos - point) / area;
                let wb = cross(c.pos - point, a.pos - point) / area;
                let wc = 1.0 - wa - wb;
                if wa < -1e-5 || wb < -1e-5 || wc < -1e-5 {
                    continue;
                }
                let mut source = [0.0; 4];
                for (vertex, weight) in [(a, wa), (b, wb), (c, wc)] {
                    for (channel, component) in source.iter_mut().zip(vertex.color.to_array()) {
                        *channel += component as f32 / 255.0 * weight;
                    }
                }
                for (channel, component) in color.iter_mut().zip(source) {
                    *channel = component + *channel * (1.0 - source[3]);
                }
            }
        }
        let [r, g, b, a] = color.map(|channel| (channel * 255.0).round() as u8);
        Color32::from_rgba_premultiplied(r, g, b, a)
    }

    #[test]
    fn beveled_icons_leave_overlapping_card_folder_and_floppy_masks_unshaded() {
        for background in [
            Color32::WHITE,
            Color32::from_gray(38),
            Color32::from_rgb(223, 71, 49),
        ] {
            for (icon, clear_point) in [
                (Icon::Cards, (7.5, 11.0)),
                (Icon::Open, (12.5, 10.5)),
                (Icon::Save, (8.0, 6.8)),
            ] {
                let (rect, meshes) = material_meshes(22.0, 2.0, |painter, rect| {
                    draw(
                        painter,
                        rect,
                        icon,
                        Color32::from_rgb(40, 114, 193),
                        background,
                    );
                });
                let point =
                    rect.min + Vec2::new(clear_point.0, clear_point.1) * (rect.width() / 16.0);
                assert_eq!(material_color_at(&meshes, point), background);
            }
        }
    }

    #[test]
    fn beveled_animation_samples_remain_finite_faded_and_inside_their_clip() {
        type Animation = fn(&Painter, Rect, Color32, f32);
        let animations: &[(&str, Animation)] = &[
            ("folder", |p, r, c, t| {
                draw_open_folder(p, r, c, Color32::TRANSPARENT, t)
            }),
            ("views", draw_views),
            ("printer", |p, r, c, t| {
                draw_print(p, r, c, Color32::TRANSPARENT, t)
            }),
            ("eye", draw_eye),
            ("undo", |p, r, c, t| draw_history(p, r, c, false, t)),
            ("redo", |p, r, c, t| draw_history(p, r, c, true, t)),
            ("timer", draw_timer),
            ("note", |p, r, c, t| {
                draw_dancing_note(p, r, c, t * 2.0, 1.0)
            }),
            ("find", draw_find),
            ("save", |p, r, c, t| {
                draw_save(p, r, c, Color32::TRANSPARENT, t)
            }),
            ("focus", draw_focus),
            ("brain", draw_brain),
            ("proofreading", draw_proofreading),
            ("preferences", |p, r, c, t| {
                draw_writer_preferences(p, r, c, Some(t * WRITER_PREFERENCES_ANIMATION_SECONDS))
            }),
            ("align left", |p, r, c, t| {
                draw_alignment(p, r, c, Icon::AlignLeft, t)
            }),
            ("justify", |p, r, c, t| {
                draw_alignment(p, r, c, Icon::AlignJustify, t)
            }),
        ];
        let ink = Color32::from_rgba_unmultiplied(67, 124, 201, 112);
        for ppp in [1.0, 1.25, 2.0] {
            for size in [14.0, 22.0] {
                for progress in [0.0, 0.15, 0.5, 1.0] {
                    for &(name, animation) in animations {
                        let (rect, meshes) = material_meshes(size, ppp, |painter, rect| {
                            animation(painter, rect, ink, progress);
                        });
                        assert_material_meshes(&meshes, ink.a());
                        for primitive in &meshes {
                            if let egui::epaint::Primitive::Mesh(mesh) = &primitive.primitive {
                                let visible_bounds =
                                    mesh.calc_bounds().intersect(primitive.clip_rect);
                                assert!(
                                    !visible_bounds.is_positive()
                                        || rect.expand(1.5).contains_rect(visible_bounds),
                                    "{name} at {progress}/{size}px/{ppp}x overflows: {visible_bounds:?}",
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
