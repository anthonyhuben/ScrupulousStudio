//! Vector interactions informed by Graphite's select, path, pen and transformation-cage tools.
//! See docs/licenses/Graphite-MIT.txt and ATTRIBUTION.md for source provenance.
use super::*;
use kurbo::{Affine, BezPath, ParamCurve, ParamCurveNearest, PathEl, Shape};
use scrupulous_studio_doc::BezierHandles;

const REFERENCE: Vec2 = vec2(640.0, 360.0);

#[derive(Clone, Copy)]
pub(super) struct Options {
    pub background: Color32,
    pub tool: Tool,
    pub color: [u8; 3],
    pub fill: Option<Color>,
    pub width: f32,
    pub opacity: f32,
    pub smoothing: f32,
    pub snap: bool,
    pub grid: bool,
}

#[derive(Clone)]
enum Operation {
    Draw(usize),
    Move,
    Resize(usize, Rect),
    Rotate(Rect),
    Marquee(bool),
    Node(usize, usize, u8),
    Erase,
    Pan(Vec2, Pos2),
}
struct Drag {
    start: Pos2,
    original: Vec<VectorShape>,
    shapes: Vec<VectorShape>,
    selection: Vec<usize>,
    operation: Operation,
    current: Pos2,
}
struct PenDraft {
    shot: Id,
    shape: VectorShape,
}

pub(super) struct DrawingEditor {
    pub shot: Option<Id>,
    pub selection: Vec<usize>,
    node: Option<(usize, usize)>,
    drag: Option<Drag>,
    pen: Option<PenDraft>,
    pub zoom: f32,
    pan: Vec2,
    pub guides: [Option<f32>; 2],
}
impl Default for DrawingEditor {
    fn default() -> Self {
        Self {
            shot: None,
            selection: Vec::new(),
            node: None,
            drag: None,
            pen: None,
            zoom: 1.0,
            pan: Vec2::ZERO,
            guides: [None; 2],
        }
    }
}
pub(super) struct Output {
    pub rect: Rect,
    pub shapes: Option<Vec<VectorShape>>,
    pub previous_path: Option<(Id, VectorShape)>,
    pub active: bool,
}

fn point(p: [f32; 2]) -> kurbo::Point {
    kurbo::Point::new(p[0] as f64, p[1] as f64)
}
pub(super) fn affine(shape: &VectorShape) -> Affine {
    Affine::new(shape.transform.map(f64::from))
}
fn egui_point(p: kurbo::Point) -> Pos2 {
    pos2(p.x as f32, p.y as f32)
}
fn to_unit(rect: Rect, p: Pos2) -> Pos2 {
    pos2(
        (p.x - rect.left()) / rect.width(),
        (p.y - rect.top()) / rect.height(),
    )
}
fn to_screen(rect: Rect, p: Pos2) -> Pos2 {
    rect.min + p.to_vec2() * rect.size()
}
fn unit_array(rect: Rect, p: Pos2) -> [f32; 2] {
    let p = to_unit(rect, p);
    [p.x.clamp(0.0, 1.0), p.y.clamp(0.0, 1.0)]
}
fn viewport(rect: Rect) -> Affine {
    Affine::translate((rect.left() as f64, rect.top() as f64))
        * Affine::scale_non_uniform(rect.width() as f64, rect.height() as f64)
}
fn is_closed(shape: &VectorShape) -> bool {
    shape.closed || matches!(shape.tool, DrawingTool::Rectangle | DrawingTool::Ellipse)
}

pub(super) fn path(shape: &VectorShape) -> BezPath {
    let mut result = BezPath::new();
    let Some(first) = shape.points.first().copied() else {
        return result;
    };
    let last = *shape.points.last().unwrap_or(&first);
    match shape.tool {
        DrawingTool::Rectangle => {
            result = kurbo::Rect::from_points(point(first), point(last)).to_path(0.001);
        }
        DrawingTool::Ellipse => {
            let bounds = kurbo::Rect::from_points(point(first), point(last));
            result = kurbo::Ellipse::new(
                bounds.center(),
                (bounds.width() * 0.5, bounds.height() * 0.5),
                0.0,
            )
            .to_path(0.001);
        }
        _ => {
            result.move_to(point(first));
            let count = shape.points.len();
            let segments = count.saturating_sub(1) + usize::from(shape.closed && count > 1);
            for index in 0..segments {
                let next = (index + 1) % count;
                if shape.tool == DrawingTool::Bezier && shape.handles.len() == count {
                    let a = shape.handles[index].outgoing.unwrap_or(shape.points[index]);
                    let b = shape.handles[next].incoming.unwrap_or(shape.points[next]);
                    result.curve_to(point(a), point(b), point(shape.points[next]));
                } else {
                    result.line_to(point(shape.points[next]));
                }
            }
            if shape.closed {
                result.close_path();
            }
        }
    }
    affine(shape) * result
}

pub(super) fn bounds(shape: &VectorShape) -> Rect {
    let b = path(shape).bounding_box();
    Rect::from_min_max(
        pos2(b.x0 as f32, b.y0 as f32),
        pos2(b.x1 as f32, b.y1 as f32),
    )
}
fn selection_bounds(shapes: &[VectorShape], selection: &[usize]) -> Option<Rect> {
    selection
        .iter()
        .filter_map(|index| shapes.get(*index))
        .map(bounds)
        .reduce(Rect::union)
}
fn flatten(shape: &VectorShape, rect: Rect) -> Vec<Pos2> {
    let path = viewport(rect) * path(shape);
    let mut points = Vec::new();
    kurbo::flatten(path, 0.45, |element| {
        if points.len() < 16_384
            && let PathEl::MoveTo(p) | PathEl::LineTo(p) = element
        {
            points.push(egui_point(p));
        }
    });
    if is_closed(shape)
        && let Some(first) = points.first().copied()
        && points
            .last()
            .is_none_or(|last| last.distance(first) > 0.0001)
    {
        points.push(first);
    }
    points
}
fn distance_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let delta = b - a;
    let t = ((p - a).dot(delta) / delta.length_sq().max(0.000001)).clamp(0.0, 1.0);
    (a + t * delta).distance(p)
}
fn contains(points: &[Pos2], p: Pos2) -> bool {
    let mut inside = false;
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    }
    inside
}
pub(super) fn hit(shapes: &[VectorShape], rect: Rect, pointer: Pos2) -> Option<usize> {
    shapes.iter().rposition(|shape| {
        if shape.hidden || shape.locked || shape.opacity == 0.0 {
            return false;
        }
        let points = flatten(shape, rect);
        let tolerance = 6.0 + shape.width * rect.width() / 1280.0;
        (shape.fill.is_some() && is_closed(shape) && contains(&points, pointer))
            || (shape.width > 0.0
                && (points
                    .windows(2)
                    .any(|pair| distance_to_segment(pointer, pair[0], pair[1]) <= tolerance)
                    || points
                        .first()
                        .is_some_and(|first| first.distance(pointer) <= tolerance)))
    })
}

// Triangulate simple concave contours instead of egui's convex-only filled paths.
fn fill_mesh(points: &[Pos2], fill: Color32, clip: Rect) -> egui::Mesh {
    let mut points = points.to_vec();
    if points.first() == points.last() {
        points.pop();
    }
    let mut mesh = egui::Mesh::default();
    if points.len() < 3 {
        return mesh;
    }
    let area: f32 = (0..points.len())
        .map(|i| {
            let a = points[i];
            let b = points[(i + 1) % points.len()];
            a.x * b.y - b.x * a.y
        })
        .sum();
    let sign = area.signum();
    for p in &points {
        mesh.colored_vertex(*p, fill);
    }
    let cross = |a: Pos2, b: Pos2, c: Pos2| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    let mut indices: Vec<usize> = (0..points.len()).collect();
    let mut budget = 200_000usize;
    while indices.len() >= 3 && budget > 0 {
        let mut found = false;
        for i in 0..indices.len() {
            if budget == 0 {
                break;
            }
            budget -= 1;
            let a = indices[(i + indices.len() - 1) % indices.len()];
            let b = indices[i];
            let c = indices[(i + 1) % indices.len()];
            if cross(points[a], points[b], points[c]) * sign <= 0.00001 {
                continue;
            }
            let mut occupied = false;
            for j in &indices {
                if budget == 0 {
                    occupied = true;
                    break;
                }
                budget -= 1;
                if *j != a
                    && *j != b
                    && *j != c
                    && cross(points[a], points[b], points[*j]) * sign >= 0.0
                    && cross(points[b], points[c], points[*j]) * sign >= 0.0
                    && cross(points[c], points[a], points[*j]) * sign >= 0.0
                {
                    occupied = true;
                    break;
                }
            }
            if occupied {
                continue;
            }
            mesh.add_triangle(a as u32, b as u32, c as u32);
            indices.remove(i);
            found = true;
            break;
        }
        if !found {
            break;
        }
    }
    if indices.len() > 2 {
        return even_odd_fill(&points, fill, clip);
    }
    mesh
}

// Bounded scan conversion also handles self-intersections and very complex contours.
fn even_odd_fill(points: &[Pos2], fill: Color32, clip: Rect) -> egui::Mesh {
    let mut mesh = egui::Mesh::default();
    let bounds = Rect::from_points(points).intersect(clip);
    if !bounds.is_positive() {
        return mesh;
    }
    let rows = (bounds.height() / 1.0).ceil().min(1600.0) as usize;
    for row in 0..rows {
        let y0 = bounds.top() + bounds.height() * row as f32 / rows as f32;
        let y1 = bounds.top() + bounds.height() * (row + 1) as f32 / rows as f32;
        let y = (y0 + y1) * 0.5;
        let mut crossings: Vec<(f32, Pos2, Pos2)> = Vec::new();
        for i in 0..points.len() {
            let a = points[i];
            let b = points[(i + 1) % points.len()];
            if (a.y > y) != (b.y > y) {
                crossings.push((a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y), a, b));
            }
        }
        crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
        for pair in crossings.as_chunks::<2>().0 {
            let edge_x = |edge: (f32, Pos2, Pos2), y: f32| {
                let (_, a, b) = edge;
                let y = y.clamp(a.y.min(b.y), a.y.max(b.y));
                (a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y)).clamp(bounds.left(), bounds.right())
            };
            let index = mesh.vertices.len() as u32;
            for p in [
                pos2(edge_x(pair[0], y0), y0),
                pos2(edge_x(pair[1], y0), y0),
                pos2(edge_x(pair[1], y1), y1),
                pos2(edge_x(pair[0], y1), y1),
            ] {
                mesh.colored_vertex(p, fill);
            }
            mesh.add_triangle(index, index + 1, index + 2);
            mesh.add_triangle(index, index + 2, index + 3);
            if mesh.vertices.len() > 500_000 {
                return mesh;
            }
        }
    }
    mesh
}

pub(super) fn paint(painter: &egui::Painter, rect: Rect, shape: &VectorShape) {
    if shape.hidden || shape.opacity <= 0.0 {
        return;
    }
    let points = flatten(shape, rect);
    if let Some(fill) = shape.fill.filter(|_| is_closed(shape)) {
        painter.add(fill_mesh(
            &points,
            color(fill).gamma_multiply(shape.opacity),
            painter.clip_rect(),
        ));
    }
    let stroke = Stroke::new(
        shape.width * rect.width() / 640.0,
        color(shape.color).gamma_multiply(shape.opacity),
    );
    if stroke.width <= 0.0 {
        return;
    }
    if points.len() == 1 {
        painter.circle_filled(points[0], stroke.width * 0.5, stroke.color);
    } else if points.len() >= 2 {
        painter.add(egui::Shape::line(points.clone(), stroke));
    }
    if (shape.tool == DrawingTool::Arrow || shape.arrow_end)
        && let (Some(first), Some(last)) = (points.first(), points.last())
    {
        let direction = (*last - *first).normalized();
        let size =
            ((shape.width * 3.0).max(10.0) * rect.width() / 640.0).min(first.distance(*last) * 0.4);
        let side = vec2(-direction.y, direction.x) * size * 0.6;
        painter.add(egui::Shape::line(
            vec![
                *last - direction * size + side,
                *last,
                *last - direction * size - side,
            ],
            stroke,
        ));
    }
}

pub(super) fn make_editable(shape: &mut VectorShape) {
    if shape.tool == DrawingTool::Bezier {
        return;
    }
    shape.arrow_end |= shape.tool == DrawingTool::Arrow;
    if matches!(shape.tool, DrawingTool::Rectangle | DrawingTool::Ellipse) {
        let a = shape.points[0];
        let b = shape.points[1];
        let (left, right, top, bottom) = (
            a[0].min(b[0]),
            a[0].max(b[0]),
            a[1].min(b[1]),
            a[1].max(b[1]),
        );
        if shape.tool == DrawingTool::Rectangle {
            shape.points = vec![[left, top], [right, top], [right, bottom], [left, bottom]];
            shape.handles = vec![BezierHandles::default(); 4];
        } else {
            let (cx, cy, rx, ry) = (
                (left + right) * 0.5,
                (top + bottom) * 0.5,
                (right - left) * 0.5,
                (bottom - top) * 0.5,
            );
            let k = 0.5522848;
            shape.points = vec![[cx + rx, cy], [cx, cy + ry], [cx - rx, cy], [cx, cy - ry]];
            shape.handles = vec![
                BezierHandles {
                    incoming: Some([cx + rx, cy - k * ry]),
                    outgoing: Some([cx + rx, cy + k * ry]),
                    smooth: true,
                },
                BezierHandles {
                    incoming: Some([cx + k * rx, cy + ry]),
                    outgoing: Some([cx - k * rx, cy + ry]),
                    smooth: true,
                },
                BezierHandles {
                    incoming: Some([cx - rx, cy + k * ry]),
                    outgoing: Some([cx - rx, cy - k * ry]),
                    smooth: true,
                },
                BezierHandles {
                    incoming: Some([cx - k * rx, cy - ry]),
                    outgoing: Some([cx + k * rx, cy - ry]),
                    smooth: true,
                },
            ];
        }
        shape.closed = true;
    } else {
        shape.handles = vec![BezierHandles::default(); shape.points.len()];
    }
    shape.tool = DrawingTool::Bezier;
}

pub(super) fn smooth_pencil(shape: &mut VectorShape, smoothing: f32) {
    if shape.points.len() < 3 || smoothing <= 0.0 {
        return;
    }
    // Reduce device-event samples first, then interpolate smooth, editable cubic segments.
    fn simplify(points: &[[f32; 2]], tolerance: f32, output: &mut Vec<[f32; 2]>) {
        if points.len() < 3 {
            return;
        }
        let a = pos2(points[0][0] * 640.0, points[0][1] * 360.0);
        let b = pos2(
            points[points.len() - 1][0] * 640.0,
            points[points.len() - 1][1] * 360.0,
        );
        let best = points
            .iter()
            .enumerate()
            .skip(1)
            .take(points.len() - 2)
            .map(|(i, p)| {
                (
                    i,
                    distance_to_segment(pos2(p[0] * 640.0, p[1] * 360.0), a, b),
                )
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((index, distance)) = best
            && distance > tolerance
        {
            simplify(&points[..=index], tolerance, output);
            output.push(points[index]);
            simplify(&points[index..], tolerance, output);
        }
    }
    let mut points = vec![shape.points[0]];
    simplify(&shape.points, 0.6 + smoothing * 2.5, &mut points);
    points.push(*shape.points.last().unwrap_or(&shape.points[0]));
    let n = points.len();
    shape.handles = (0..n)
        .map(|i| {
            let previous = points[i.saturating_sub(1)];
            let next = points[(i + 1).min(n - 1)];
            let tangent = [(next[0] - previous[0]) / 6.0, (next[1] - previous[1]) / 6.0];
            BezierHandles {
                incoming: (i > 0).then_some([points[i][0] - tangent[0], points[i][1] - tangent[1]]),
                outgoing: (i + 1 < n)
                    .then_some([points[i][0] + tangent[0], points[i][1] + tangent[1]]),
                smooth: true,
            }
        })
        .collect();
    shape.points = points;
    shape.tool = DrawingTool::Bezier;
}

fn rotation_handle(bounds: Rect, frame: Rect) -> Pos2 {
    let point = if bounds.top() - 24.0 >= frame.top() + 5.0 {
        bounds.center_top() - vec2(0.0, 24.0)
    } else {
        bounds.center_bottom() + vec2(0.0, 24.0)
    };
    frame.shrink(6.0).clamp(point)
}
fn handles(bounds: Rect) -> [Pos2; 8] {
    [
        bounds.left_top(),
        bounds.center_top(),
        bounds.right_top(),
        bounds.right_center(),
        bounds.right_bottom(),
        bounds.center_bottom(),
        bounds.left_bottom(),
        bounds.left_center(),
    ]
}
fn node_hit(shape: &VectorShape, rect: Rect, pointer: Pos2) -> Option<(usize, u8)> {
    let transform = viewport(rect) * affine(shape);
    for (i, p) in shape.points.iter().enumerate() {
        if let Some(h) = shape.handles.get(i) {
            for (kind, handle) in [(1, h.incoming), (2, h.outgoing)] {
                if handle.is_some_and(|handle| {
                    egui_point(transform * point(handle))
                        .distance(egui_point(transform * point(*p)))
                        > 5.0
                        && egui_point(transform * point(handle)).distance(pointer) <= 7.0
                }) {
                    return Some((i, kind));
                }
            }
        }
        if egui_point(transform * point(*p)).distance(pointer) <= 8.0 {
            return Some((i, 0));
        }
    }
    None
}
fn transform_shapes(shapes: &mut [VectorShape], selection: &[usize], transform: Affine) {
    for index in selection {
        if let Some(shape) = shapes
            .get_mut(*index)
            .filter(|shape| !shape.locked && !shape.hidden)
        {
            shape.transform = (transform * affine(shape)).as_coeffs().map(|v| v as f32);
        }
    }
}
fn resize_transform(b: Rect, handle: usize, pointer: Pos2, modifiers: egui::Modifiers) -> Affine {
    // Graphite's opposite-edge pivot, Alt center pivot and Shift aspect constraint.
    let moving = handles(b)[handle];
    let pivot = if modifiers.alt {
        b.center()
    } else {
        handles(b)[(handle + 4) % 8]
    };
    let original = moving - pivot;
    let current = pointer - pivot;
    let mut sx = if original.x.abs() > 0.0001 {
        current.x / original.x
    } else {
        1.0
    };
    let mut sy = if original.y.abs() > 0.0001 {
        current.y / original.y
    } else {
        1.0
    };
    if modifiers.shift {
        let scale = if (sx - 1.0).abs() > (sy - 1.0).abs() {
            sx
        } else {
            sy
        };
        sx = scale;
        sy = scale;
    }
    sx = sx.clamp(0.01, 100.0);
    sy = sy.clamp(0.01, 100.0);
    Affine::translate((pivot.x as f64, pivot.y as f64))
        * Affine::scale_non_uniform(sx as f64, sy as f64)
        * Affine::translate((-pivot.x as f64, -pivot.y as f64))
}

impl DrawingEditor {
    pub fn pending_shot(&self) -> Option<Id> {
        self.pen.as_ref().map(|pen| pen.shot)
    }
    pub fn reset_view(&mut self) {
        self.zoom = 1.0;
        self.pan = Vec2::ZERO;
    }
    pub fn cancel(&mut self) {
        self.drag = None;
        self.pen = None;
        self.guides = [None; 2];
    }
    pub fn clear_selection(&mut self) {
        self.selection.clear();
        self.node = None;
        self.cancel();
    }
    fn activate(&mut self, shot: Id) {
        if self.shot != Some(shot) {
            self.clear_selection();
            self.shot = Some(shot);
            self.zoom = 1.0;
            self.pan = Vec2::ZERO;
        }
    }
    pub fn select(&mut self, shot: Id, index: usize, extend: bool) {
        self.activate(shot);
        if extend {
            if let Some(at) = self.selection.iter().position(|i| *i == index) {
                self.selection.remove(at);
            } else {
                self.selection.push(index);
            }
        } else {
            self.selection = vec![index];
        }
    }
    pub fn finish_pen(&mut self, shapes: &[VectorShape], close: bool) -> Option<Vec<VectorShape>> {
        let mut draft = self.pen.take()?;
        if draft.shape.points.len() < 2 {
            return None;
        }
        draft.shape.closed = close;
        let mut shapes = shapes.to_vec();
        shapes.push(draft.shape);
        self.selection = vec![shapes.len() - 1];
        Some(shapes)
    }
    fn snap_point(
        &mut self,
        p: Pos2,
        shapes: &[VectorShape],
        rect: Rect,
        options: Options,
        excluded: &[usize],
    ) -> Pos2 {
        self.guides = [None; 2];
        if !options.snap {
            return p;
        }
        let mut targets = [vec![0.0, 0.5, 1.0], vec![0.0, 0.5, 1.0]];
        for (index, shape) in shapes
            .iter()
            .enumerate()
            .filter(|(index, shape)| !excluded.contains(index) && !shape.hidden)
        {
            let _ = index;
            let b = bounds(shape);
            targets[0].extend([b.left(), b.center().x, b.right()]);
            targets[1].extend([b.top(), b.center().y, b.bottom()]);
        }
        let mut result = p;
        for axis in 0..2 {
            if options.grid {
                targets[axis]
                    .push((p[axis] * REFERENCE[axis] / 20.0).round() * 20.0 / REFERENCE[axis]);
            }
            if let Some(target) = targets[axis]
                .iter()
                .min_by(|a, b| (**a - p[axis]).abs().total_cmp(&(**b - p[axis]).abs()))
                && (*target - p[axis]).abs() * rect.size()[axis] < 6.0
            {
                result[axis] = *target;
                self.guides[axis] = Some(*target);
            }
        }
        result
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        shot: &StoryboardShot,
        width: f32,
        options: Options,
    ) -> Output {
        let (frame, response) =
            ui.allocate_exact_size(vec2(width, width * 9.0 / 16.0), Sense::click_and_drag());
        let mut output = Output {
            rect: frame,
            shapes: None,
            previous_path: None,
            active: false,
        };
        if !ui.is_rect_visible(frame) && !(self.drag.is_some() && self.shot == Some(shot.id)) {
            return output;
        }
        if self.shot != Some(shot.id)
            && (response.clicked_by(egui::PointerButton::Primary) || response.drag_started())
            && let Some(pen) = self.pen.take()
            && pen.shape.points.len() >= 2
        {
            output.previous_path = Some((pen.shot, pen.shape));
        }
        if self.shot == Some(shot.id) {
            self.selection
                .retain(|i| shot.shapes.get(*i).is_some_and(|s| !s.hidden && !s.locked));
        }
        if response.hovered()
            && self.drag.is_none()
            && !ui.input(|input| {
                input.key_down(egui::Key::Space)
                    || input.pointer.button_down(egui::PointerButton::Middle)
            })
        {
            let factor = ui.input(|input| input.zoom_delta());
            let scroll = ui.input(|input| {
                if input.modifiers.command || input.modifiers.ctrl {
                    input.smooth_scroll_delta.y
                } else {
                    0.0
                }
            });
            if factor != 1.0 || scroll != 0.0 {
                self.activate(shot.id);
                let previous = self.zoom;
                self.zoom = (self.zoom * factor * (scroll * 0.005).exp()).clamp(1.0, 8.0);
                if let Some(pointer) = response.hover_pos() {
                    let offset = pointer - frame.center();
                    self.pan = offset - (offset - self.pan) * (self.zoom / previous);
                }
                if self.zoom == 1.0 {
                    self.pan = Vec2::ZERO;
                }
                ui.input_mut(|input| input.smooth_scroll_delta = Vec2::ZERO);
                ui.ctx().request_repaint();
            }
        }
        let active = self.shot == Some(shot.id);
        let zoom = if active { self.zoom } else { 1.0 };
        let pan = if active { self.pan } else { Vec2::ZERO };
        let rect = Rect::from_center_size(frame.center() + pan, frame.shrink(3.0).size() * zoom);
        let pointer = response
            .interact_pointer_pos()
            .or_else(|| response.hover_pos());
        let modifiers = ui.input(|i| i.modifiers);
        let panning = ui.input(|i| i.key_down(egui::Key::Space));
        if response.hovered() {
            ui.ctx().set_cursor_icon(if panning {
                egui::CursorIcon::Grab
            } else if options.tool == Tool::Select {
                egui::CursorIcon::Default
            } else {
                egui::CursorIcon::Crosshair
            });
        }
        if response.drag_started_by(egui::PointerButton::Primary)
            || response.drag_started_by(egui::PointerButton::Middle)
        {
            self.activate(shot.id);
            output.active = true;
            response.request_focus();
            let start = ui
                .input(|i| i.pointer.press_origin())
                .or(pointer)
                .unwrap_or(frame.center());
            let unit = to_unit(rect, start);
            let mut shapes = shot.shapes.clone();
            let hit = hit(&shapes, rect, start);
            let mut operation = Operation::Marquee(modifiers.shift);
            if panning || response.drag_started_by(egui::PointerButton::Middle) {
                operation = Operation::Pan(self.pan, start);
            } else if options.tool == Tool::Pen {
                self.place_pen_anchor(shot.id, rect, start, options, &shapes);
                if let Some(pen) = &self.pen {
                    operation = Operation::Node(usize::MAX, pen.shape.points.len() - 1, 2);
                }
            } else if options.tool == Tool::Nodes {
                let selected = self.selection.last().copied().or(hit);
                if let Some(index) = selected {
                    make_editable(&mut shapes[index]);
                    self.selection = vec![index];
                    if let Some((node, kind)) = node_hit(&shapes[index], rect, start) {
                        self.node = Some((index, node));
                        operation = Operation::Node(index, node, kind);
                    } else if let Some(index) = hit {
                        self.selection = vec![index];
                    }
                }
            } else if options.tool == Tool::Select {
                if let Some(b) = selection_bounds(&shapes, &self.selection) {
                    let screen = Rect::from_min_max(to_screen(rect, b.min), to_screen(rect, b.max));
                    let rotate = rotation_handle(screen, frame);
                    if rotate.distance(start) <= 8.0 {
                        operation = Operation::Rotate(b);
                    } else if let Some(handle) = handles(screen)
                        .iter()
                        .position(|p| p.distance(start) <= 7.0)
                    {
                        operation = Operation::Resize(handle, b);
                    } else if let Some(index) = hit {
                        if !self.selection.contains(&index) {
                            self.select(shot.id, index, modifiers.shift);
                        }
                        operation = Operation::Move;
                    }
                } else if let Some(index) = hit {
                    self.select(shot.id, index, modifiers.shift);
                    operation = Operation::Move;
                }
                if matches!(operation, Operation::Marquee(false)) {
                    self.selection.clear();
                }
                if matches!(operation, Operation::Move) && modifiers.alt {
                    let mut copies = Vec::new();
                    for index in &self.selection {
                        copies.push(shapes[*index].clone());
                    }
                    let begin = shapes.len();
                    shapes.extend(copies);
                    self.selection = (begin..shapes.len()).collect();
                }
            } else if let Tool::Draw(tool) = options.tool {
                let p = unit_array(rect, start);
                let index = shapes.len();
                shapes.push(VectorShape {
                    tool,
                    points: if tool == DrawingTool::Pencil {
                        vec![p]
                    } else {
                        vec![p, p]
                    },
                    color: doc_color(options.color),
                    fill: options.fill,
                    width: options.width,
                    opacity: options.opacity,
                    ..Default::default()
                });
                operation = Operation::Draw(index);
                self.selection.clear();
            } else if options.tool == Tool::Erase {
                operation = Operation::Erase;
            }
            self.drag = Some(Drag {
                start: unit,
                original: shapes.clone(),
                shapes,
                selection: self.selection.clone(),
                operation,
                current: unit,
            });
        }
        if self.drag.is_some()
            && self.shot == Some(shot.id)
            && let Some(pointer) = pointer
        {
            let Some(mut drag) = self.drag.take() else {
                return output;
            };
            let mut current = to_unit(rect, pointer);
            if !matches!(drag.operation, Operation::Pan(_, _)) {
                current = self.snap_point(current, &drag.original, rect, options, &drag.selection);
            }
            drag.current = current;
            match drag.operation.clone() {
                Operation::Draw(index) => {
                    let shape = &mut drag.shapes[index];
                    if shape.tool == DrawingTool::Pencil {
                        let p = unit_array(rect, pointer);
                        if shape.points.len() < 4096
                            && shape.points.last().is_none_or(|last| {
                                to_screen(rect, pos2(last[0], last[1])).distance(pointer) > 1.2
                            })
                        {
                            shape.points.push(p);
                        }
                    } else {
                        let start = drag.start;
                        let mut delta = current - start;
                        if modifiers.shift {
                            if matches!(shape.tool, DrawingTool::Rectangle | DrawingTool::Ellipse) {
                                let side = (delta.x * rect.width())
                                    .abs()
                                    .max((delta.y * rect.height()).abs());
                                delta = vec2(
                                    side / rect.width() * delta.x.signum(),
                                    side / rect.height() * delta.y.signum(),
                                );
                            } else {
                                let physical = delta * rect.size();
                                let angle = (physical.angle() / std::f32::consts::FRAC_PI_4)
                                    .round()
                                    * std::f32::consts::FRAC_PI_4;
                                delta = Vec2::angled(angle) * physical.length() / rect.size();
                            }
                        }
                        let a = if modifiers.alt { start - delta } else { start };
                        let b = start + delta;
                        shape.points = vec![
                            [a.x.clamp(0.0, 1.0), a.y.clamp(0.0, 1.0)],
                            [b.x.clamp(0.0, 1.0), b.y.clamp(0.0, 1.0)],
                        ];
                    }
                }
                Operation::Move => {
                    let mut delta = to_unit(rect, pointer) - drag.start;
                    if options.snap
                        && let Some(b) = selection_bounds(&drag.original, &drag.selection)
                    {
                        let mut best = [6.0_f32; 2];
                        let mut correction = Vec2::ZERO;
                        let mut guides = [None; 2];
                        for feature in [b.min, b.center(), b.max] {
                            let moved = feature + delta;
                            let snapped = self.snap_point(
                                moved,
                                &drag.original,
                                rect,
                                options,
                                &drag.selection,
                            );
                            for axis in 0..2 {
                                let distance =
                                    (snapped[axis] - moved[axis]).abs() * rect.size()[axis];
                                if self.guides[axis].is_some() && distance < best[axis] {
                                    best[axis] = distance;
                                    correction[axis] = snapped[axis] - moved[axis];
                                    guides[axis] = self.guides[axis];
                                }
                            }
                        }
                        delta += correction;
                        self.guides = guides;
                    }
                    if modifiers.shift {
                        if (delta.x * rect.width()).abs() > (delta.y * rect.height()).abs() {
                            delta.y = 0.0;
                        } else {
                            delta.x = 0.0;
                        }
                    }
                    drag.shapes = drag.original.clone();
                    transform_shapes(
                        &mut drag.shapes,
                        &drag.selection,
                        Affine::translate((delta.x as f64, delta.y as f64)),
                    );
                }
                Operation::Resize(handle, b) => {
                    drag.shapes = drag.original.clone();
                    transform_shapes(
                        &mut drag.shapes,
                        &drag.selection,
                        resize_transform(b, handle, current, modifiers),
                    );
                }
                Operation::Rotate(b) => {
                    let c = b.center();
                    let a = (drag.start - c) * REFERENCE;
                    let d = (current - c) * REFERENCE;
                    let mut angle = d.angle() - a.angle();
                    if modifiers.shift {
                        angle = (angle / (std::f32::consts::PI / 12.0)).round()
                            * (std::f32::consts::PI / 12.0);
                    }
                    let transform = Affine::translate((c.x as f64, c.y as f64))
                        * Affine::scale_non_uniform(1.0 / 640.0, 1.0 / 360.0)
                        * Affine::rotate(angle as f64)
                        * Affine::scale_non_uniform(640.0, 360.0)
                        * Affine::translate((-c.x as f64, -c.y as f64));
                    drag.shapes = drag.original.clone();
                    transform_shapes(&mut drag.shapes, &drag.selection, transform);
                }
                Operation::Node(index, node, kind) => {
                    if index == usize::MAX {
                        if let Some(pen) = &mut self.pen {
                            let p = pen.shape.points[node];
                            let delta = current - pos2(p[0], p[1]);
                            pen.shape.handles[node] = BezierHandles {
                                incoming: Some([
                                    (p[0] - delta.x).clamp(-4.0, 5.0),
                                    (p[1] - delta.y).clamp(-4.0, 5.0),
                                ]),
                                outgoing: Some([
                                    (p[0] + delta.x).clamp(-4.0, 5.0),
                                    (p[1] + delta.y).clamp(-4.0, 5.0),
                                ]),
                                smooth: true,
                            };
                        }
                    } else {
                        drag.shapes = drag.original.clone();
                        let shape = &mut drag.shapes[index];
                        let local = affine(shape).inverse() * point([current.x, current.y]);
                        let range = (-4.0, 5.0);
                        let p = [
                            (local.x as f32).clamp(range.0, range.1),
                            (local.y as f32).clamp(range.0, range.1),
                        ];
                        if kind == 0 {
                            let old = shape.points[node];
                            let delta = [p[0] - old[0], p[1] - old[1]];
                            shape.points[node] = p;
                            let handles = &mut shape.handles[node];
                            for handle in [&mut handles.incoming, &mut handles.outgoing]
                                .into_iter()
                                .flatten()
                            {
                                handle[0] = (handle[0] + delta[0]).clamp(-4.0, 5.0);
                                handle[1] = (handle[1] + delta[1]).clamp(-4.0, 5.0);
                            }
                        } else {
                            let anchor = shape.points[node];
                            let h = &mut shape.handles[node];
                            if kind == 1 {
                                h.incoming = Some(p);
                            } else {
                                h.outgoing = Some(p);
                            }
                            if h.smooth && !modifiers.alt {
                                let mirrored = Some([
                                    (2.0 * anchor[0] - p[0]).clamp(-4.0, 5.0),
                                    (2.0 * anchor[1] - p[1]).clamp(-4.0, 5.0),
                                ]);
                                if kind == 1 {
                                    h.outgoing = mirrored;
                                } else {
                                    h.incoming = mirrored;
                                }
                            }
                            if modifiers.alt {
                                h.smooth = false;
                            }
                        }
                    }
                }
                Operation::Erase => {
                    if let Some(index) = hit(&drag.shapes, rect, pointer) {
                        drag.shapes.remove(index);
                    }
                }
                Operation::Pan(original, start) => {
                    self.pan = original + (pointer - start);
                    self.guides = [None; 2];
                }
                Operation::Marquee(_) => {}
            }
            self.drag = Some(drag);
        }
        let stopped = response.drag_stopped_by(egui::PointerButton::Primary)
            || response.drag_stopped_by(egui::PointerButton::Middle);
        let mut committed = None;
        if stopped
            && self.shot == Some(shot.id)
            && let Some(mut drag) = self.drag.take()
        {
            match drag.operation {
                Operation::Marquee(extend) => {
                    let area = Rect::from_two_pos(drag.start, drag.current);
                    let mut selected = if extend { drag.selection } else { Vec::new() };
                    for (i, shape) in shot
                        .shapes
                        .iter()
                        .enumerate()
                        .filter(|(_, s)| !s.hidden && !s.locked)
                    {
                        if area.contains_rect(bounds(shape)) && !selected.contains(&i) {
                            selected.push(i);
                        }
                    }
                    self.selection = selected;
                }
                Operation::Draw(index) => {
                    if drag.shapes[index].tool == DrawingTool::Pencil {
                        smooth_pencil(&mut drag.shapes[index], options.smoothing);
                    }
                    self.selection = vec![index];
                    committed = Some(drag.shapes);
                }
                Operation::Node(usize::MAX, _, _) | Operation::Pan(_, _) => {}
                Operation::Erase => {
                    self.selection.clear();
                    if drag.shapes != shot.shapes {
                        committed = Some(drag.shapes);
                    }
                }
                _ => {
                    if drag.shapes != shot.shapes {
                        committed = Some(drag.shapes);
                    }
                }
            }
            self.guides = [None; 2];
        }
        if response.clicked_by(egui::PointerButton::Primary)
            && let Some(pointer) = pointer
        {
            self.activate(shot.id);
            output.active = true;
            response.request_focus();
            match options.tool {
                Tool::Select | Tool::Nodes => {
                    if let Some(index) = hit(&shot.shapes, rect, pointer) {
                        self.select(shot.id, index, modifiers.shift);
                        if options.tool == Tool::Nodes {
                            let mut shapes = shot.shapes.clone();
                            make_editable(&mut shapes[index]);
                            self.node = node_hit(&shapes[index], rect, pointer)
                                .map(|(node, _)| (index, node));
                            if response.double_clicked()
                                && self.node.is_none()
                                && let Some(node) = insert_anchor(&mut shapes[index], rect, pointer)
                            {
                                self.node = Some((index, node));
                                committed = Some(shapes);
                            }
                        }
                    } else if !modifiers.shift {
                        self.selection.clear();
                        self.node = None;
                    }
                }
                Tool::Erase => {
                    if let Some(index) = hit(&shot.shapes, rect, pointer) {
                        let mut shapes = shot.shapes.clone();
                        shapes.remove(index);
                        committed = Some(shapes);
                        self.selection.clear();
                    }
                }
                Tool::Pen => {
                    let close = self.pen.as_ref().is_some_and(|pen| {
                        pen.shot == shot.id
                            && pen.shape.points.len() >= 3
                            && to_screen(rect, pos2(pen.shape.points[0][0], pen.shape.points[0][1]))
                                .distance(pointer)
                                < 9.0
                    });
                    if close {
                        committed = self.finish_pen(&shot.shapes, true);
                    } else {
                        self.place_pen_anchor(shot.id, rect, pointer, options, &shot.shapes);
                    }
                    if response.double_clicked() {
                        committed = self.finish_pen(&shot.shapes, false);
                    }
                }
                Tool::Draw(DrawingTool::Pencil) => {
                    let mut shapes = shot.shapes.clone();
                    self.selection = vec![shapes.len()];
                    shapes.push(VectorShape {
                        points: vec![unit_array(rect, pointer)],
                        color: doc_color(options.color),
                        width: options.width,
                        opacity: options.opacity,
                        ..Default::default()
                    });
                    committed = Some(shapes);
                }
                _ => {}
            }
        }
        let shapes = committed
            .as_deref()
            .or_else(|| {
                self.drag
                    .as_ref()
                    .filter(|_| self.shot == Some(shot.id))
                    .map(|drag| drag.shapes.as_slice())
            })
            .unwrap_or(&shot.shapes);
        let active = self.shot == Some(shot.id);
        let rect = if active {
            Rect::from_center_size(
                frame.center() + self.pan,
                frame.shrink(3.0).size() * self.zoom,
            )
        } else {
            rect
        };
        let painter = ui.painter().with_clip_rect(frame.intersect(ui.clip_rect()));
        painter.rect_filled(frame, 3, options.background);
        if options.grid {
            let step = 20.0 * rect.width() / 640.0;
            if step >= 8.0 {
                let mut x = rect.left();
                while x <= rect.right() {
                    painter.vline(
                        x,
                        frame.y_range(),
                        Stroke::new(
                            0.5,
                            Color32::from_gray(if options.background.intensity() < 0.5 {
                                75
                            } else {
                                235
                            }),
                        ),
                    );
                    x += step;
                }
                let mut y = rect.top();
                while y <= rect.bottom() {
                    painter.hline(
                        frame.x_range(),
                        y,
                        Stroke::new(
                            0.5,
                            Color32::from_gray(if options.background.intensity() < 0.5 {
                                75
                            } else {
                                235
                            }),
                        ),
                    );
                    y += step;
                }
            }
        }
        for shape in shapes {
            paint(&painter, rect, shape);
        }
        if shapes.is_empty() && self.pen.is_none() {
            painter.text(
                frame.center(),
                Align2::CENTER_CENTER,
                "Draw your shot here",
                FontId::proportional(15.0),
                Color32::from_gray(160),
            );
        }
        let accent = crate::theme::accent_color(options.background.intensity() < 0.5);
        if self.shot == Some(shot.id) {
            if options.tool == Tool::Nodes {
                for index in &self.selection {
                    if let Some(shape) = shapes.get(*index) {
                        let mut editable = shape.clone();
                        make_editable(&mut editable);
                        paint_nodes(&painter, rect, &editable, accent);
                    }
                }
            } else if let Some(b) = selection_bounds(shapes, &self.selection) {
                let b = Rect::from_min_max(to_screen(rect, b.min), to_screen(rect, b.max));
                painter.rect_stroke(b, 0, Stroke::new(1.0, accent), StrokeKind::Middle);
                for handle in handles(b) {
                    painter.rect_filled(
                        Rect::from_center_size(handle, vec2(7.0, 7.0)),
                        0,
                        Color32::WHITE,
                    );
                    painter.rect_stroke(
                        Rect::from_center_size(handle, vec2(7.0, 7.0)),
                        0,
                        Stroke::new(1.0, accent),
                        StrokeKind::Middle,
                    );
                }
                let rotate = rotation_handle(b, frame);
                painter.line_segment([b.center_top(), rotate], Stroke::new(1.0, accent));
                painter.circle_filled(rotate, 4.0, Color32::WHITE);
                painter.circle_stroke(rotate, 4.0, Stroke::new(1.0, accent));
            }
            if let Some(drag) = &self.drag
                && matches!(drag.operation, Operation::Marquee(_))
            {
                let area =
                    Rect::from_two_pos(to_screen(rect, drag.start), to_screen(rect, drag.current));
                painter.rect_filled(area, 0, accent.gamma_multiply(0.1));
                painter.rect_stroke(area, 0, Stroke::new(1.0, accent), StrokeKind::Inside);
            }
            for axis in 0..2 {
                if let Some(value) = self.guides[axis] {
                    if axis == 0 {
                        painter.vline(
                            rect.left() + value * rect.width(),
                            frame.y_range(),
                            Stroke::new(1.0, Color32::LIGHT_RED),
                        );
                    } else {
                        painter.hline(
                            frame.x_range(),
                            rect.top() + value * rect.height(),
                            Stroke::new(1.0, Color32::LIGHT_RED),
                        );
                    }
                }
            }
        }
        if let Some(pen) = &self.pen
            && pen.shot == shot.id
        {
            paint(&painter, rect, &pen.shape);
            paint_nodes(&painter, rect, &pen.shape, accent);
            if let (Some(last), Some(pointer)) = (pen.shape.points.last(), pointer) {
                painter.line_segment(
                    [to_screen(rect, pos2(last[0], last[1])), pointer],
                    Stroke::new(1.0, accent),
                );
            }
        }
        painter.rect_stroke(
            frame,
            3,
            Stroke::new(
                if active { 2.0 } else { 1.0 },
                if active {
                    accent
                } else {
                    Color32::from_gray(170)
                },
            ),
            StrokeKind::Inside,
        );
        output.shapes = committed;
        if output.shapes.is_some() || self.drag.is_some() {
            ui.ctx().request_repaint();
        }
        output
    }
    fn place_pen_anchor(
        &mut self,
        shot: Id,
        rect: Rect,
        pointer: Pos2,
        options: Options,
        shapes: &[VectorShape],
    ) {
        let p = self.snap_point(to_unit(rect, pointer), shapes, rect, options, &[]);
        let p = [p.x.clamp(0.0, 1.0), p.y.clamp(0.0, 1.0)];
        if self.pen.is_none() {
            self.pen = Some(PenDraft {
                shot,
                shape: VectorShape {
                    tool: DrawingTool::Bezier,
                    points: Vec::new(),
                    handles: Vec::new(),
                    color: doc_color(options.color),
                    fill: options.fill,
                    width: options.width,
                    opacity: options.opacity,
                    ..Default::default()
                },
            });
        }
        if let Some(pen) = &mut self.pen
            && pen.shot == shot
            && pen.shape.points.len() < 4096
        {
            if pen
                .shape
                .points
                .last()
                .is_none_or(|last| to_screen(rect, pos2(last[0], last[1])).distance(pointer) > 2.0)
            {
                pen.shape.points.push(p);
                pen.shape.handles.push(BezierHandles::default());
            }
        }
    }
    pub fn delete_node(&mut self, shapes: &[VectorShape]) -> Option<Vec<VectorShape>> {
        let (index, node) = self.node?;
        if !self.selection.contains(&index) {
            return None;
        }
        let mut shapes = shapes.to_vec();
        let shape = shapes.get_mut(index)?;
        if shape.locked || shape.hidden {
            return None;
        }
        make_editable(shape);
        if shape.points.len() <= if shape.closed { 3 } else { 2 } || node >= shape.points.len() {
            return None;
        }
        shape.points.remove(node);
        shape.handles.remove(node);
        self.node = None;
        Some(shapes)
    }
    pub fn nudge(&mut self, shapes: &[VectorShape], delta: Vec2) -> Vec<VectorShape> {
        let mut shapes = shapes.to_vec();
        transform_shapes(
            &mut shapes,
            &self.selection,
            Affine::translate(((delta.x / 640.0) as f64, (delta.y / 360.0) as f64)),
        );
        shapes
    }
    pub fn duplicate(&mut self, shapes: &[VectorShape]) -> Vec<VectorShape> {
        let mut shapes = shapes.to_vec();
        let begin = shapes.len();
        let mut selection = self.selection.clone();
        selection.sort_unstable();
        selection.dedup();
        for index in selection {
            if let Some(shape) = shapes
                .get(index)
                .filter(|shape| !shape.locked && !shape.hidden)
                .cloned()
            {
                shapes.push(shape);
            }
        }
        self.selection = (begin..shapes.len()).collect();
        transform_shapes(
            &mut shapes,
            &self.selection,
            Affine::translate((12.0 / 640.0, 12.0 / 360.0)),
        );
        shapes
    }
    pub fn delete(&mut self, shapes: &[VectorShape]) -> Vec<VectorShape> {
        let shapes = shapes
            .iter()
            .enumerate()
            .filter(|(i, shape)| !self.selection.contains(i) || shape.locked || shape.hidden)
            .map(|(_, s)| s.clone())
            .collect();
        self.selection.clear();
        shapes
    }
}
/// Insert a node by splitting the nearest cubic, preserving its exact silhouette.
fn insert_anchor(shape: &mut VectorShape, rect: Rect, pointer: Pos2) -> Option<usize> {
    if shape.points.len() >= 4096 {
        return None;
    }
    make_editable(shape);
    let n = shape.points.len();
    let count = n - 1 + usize::from(shape.closed);
    let transform = viewport(rect) * affine(shape);
    let nearest = (0..count)
        .map(|index| {
            let next = (index + 1) % n;
            let curve = kurbo::CubicBez::new(
                point(shape.points[index]),
                point(shape.handles[index].outgoing.unwrap_or(shape.points[index])),
                point(shape.handles[next].incoming.unwrap_or(shape.points[next])),
                point(shape.points[next]),
            );
            let distance = (transform * curve)
                .nearest(kurbo::Point::new(pointer.x as f64, pointer.y as f64), 0.05);
            (index, curve, distance)
        })
        .min_by(|a, b| a.2.distance_sq.total_cmp(&b.2.distance_sq))?;
    let (index, curve, nearest) = nearest;
    if nearest.distance_sq > 64.0 || !(0.01..=0.99).contains(&nearest.t) {
        return None;
    }
    let left = curve.subsegment(0.0..nearest.t);
    let right = curve.subsegment(nearest.t..1.0);
    let coords = |p: kurbo::Point| [p.x as f32, p.y as f32];
    let next = (index + 1) % n;
    shape.handles[index].outgoing = Some(coords(left.p1));
    shape.handles[next].incoming = Some(coords(right.p2));
    let inserted = index + 1;
    shape.points.insert(inserted, coords(left.p3));
    shape.handles.insert(
        inserted,
        BezierHandles {
            incoming: Some(coords(left.p2)),
            outgoing: Some(coords(right.p1)),
            smooth: true,
        },
    );
    Some(inserted)
}

pub(super) fn svg(shapes: &[VectorShape]) -> String {
    let mut svg = String::from(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 640 360" width="640" height="360">"#,
    );
    let hex = |color: Color| format!("#{:02x}{:02x}{:02x}", color.0, color.1, color.2);
    for shape in shapes.iter().filter(|shape| !shape.hidden) {
        let geometry = Affine::scale_non_uniform(640.0, 360.0) * path(shape);
        let fill = shape
            .fill
            .filter(|_| is_closed(shape))
            .map_or_else(|| String::from("none"), hex);
        svg.push_str(&format!(r#"<path d="{}" fill="{fill}" fill-rule="evenodd" stroke="{}" stroke-width="{}" opacity="{}" stroke-linecap="round" stroke-linejoin="round"/>"#,geometry.to_svg(),hex(shape.color),shape.width,shape.opacity));
        if shape.tool == DrawingTool::Arrow || shape.arrow_end {
            let points = flatten(shape, Rect::from_min_size(Pos2::ZERO, REFERENCE));
            if let (Some(first), Some(last)) = (points.first(), points.last()) {
                let direction = (*last - *first).normalized();
                let size = (shape.width * 3.0)
                    .max(10.0)
                    .min(first.distance(*last) * 0.4);
                let side = vec2(-direction.y, direction.x) * size * 0.6;
                let a = *last - direction * size + side;
                let b = *last - direction * size - side;
                svg.push_str(&format!(r#"<path d="M {} {} L {} {} L {} {}" fill="none" stroke="{}" stroke-width="{}" opacity="{}" stroke-linecap="round" stroke-linejoin="round"/>"#,a.x,a.y,last.x,last.y,b.x,b.y,hex(shape.color),shape.width,shape.opacity));
            }
        }
    }
    svg.push_str("</svg>");
    svg
}

fn paint_nodes(painter: &egui::Painter, rect: Rect, shape: &VectorShape, accent: Color32) {
    let transform = viewport(rect) * affine(shape);
    for (index, anchor) in shape.points.iter().enumerate() {
        let center = egui_point(transform * point(*anchor));
        if let Some(handles) = shape.handles.get(index) {
            for handle in [handles.incoming, handles.outgoing].into_iter().flatten() {
                let p = egui_point(transform * point(handle));
                painter.line_segment([center, p], Stroke::new(1.0, accent));
                painter.circle_filled(p, 3.5, Color32::WHITE);
                painter.circle_stroke(p, 3.5, Stroke::new(1.0, accent));
            }
        }
        painter.rect_filled(Rect::from_center_size(center, vec2(7.0, 7.0)), 0, accent);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    fn rectangle() -> VectorShape {
        VectorShape {
            tool: DrawingTool::Rectangle,
            points: vec![[0.1, 0.2], [0.4, 0.6]],
            fill: Some(Color(120, 160, 220)),
            ..Default::default()
        }
    }
    #[test]
    fn storyboard_vector_curves_keep_geometry_when_made_editable() {
        for tool in [DrawingTool::Rectangle, DrawingTool::Ellipse] {
            let mut shape = rectangle();
            shape.tool = tool;
            let before = bounds(&shape);
            make_editable(&mut shape);
            assert_eq!(shape.tool, DrawingTool::Bezier);
            assert_eq!(shape.points.len(), 4);
            let after = bounds(&shape);
            assert!((before.min - after.min).length() < 0.00001);
            assert!((before.max - after.max).length() < 0.00001);
        }
    }
    #[test]
    fn storyboard_vector_fill_and_hit_testing_respect_concavity_visibility_and_locks() {
        let shape = VectorShape {
            tool: DrawingTool::Bezier,
            points: vec![[0.1, 0.1], [0.9, 0.1], [0.5, 0.5], [0.9, 0.9], [0.1, 0.9]],
            handles: vec![Default::default(); 5],
            closed: true,
            fill: Some(Color(10, 20, 30)),
            width: 0.0,
            ..Default::default()
        };
        let rect = Rect::from_min_size(Pos2::ZERO, REFERENCE);
        assert_eq!(
            hit(std::slice::from_ref(&shape), rect, pos2(150.0, 180.0)),
            Some(0)
        );
        assert_eq!(
            hit(std::slice::from_ref(&shape), rect, pos2(550.0, 180.0)),
            None
        );
        let points = flatten(&shape, rect);
        let mesh = fill_mesh(&points, Color32::RED, rect);
        assert_eq!(mesh.indices.len(), 9);
        let mut hidden = shape.clone();
        hidden.hidden = true;
        assert_eq!(hit(&[hidden], rect, pos2(150.0, 180.0)), None);
        let mut locked = shape;
        locked.locked = true;
        assert_eq!(hit(&[locked], rect, pos2(150.0, 180.0)), None);
        let bowtie = [
            pos2(0.0, 0.0),
            pos2(100.0, 100.0),
            pos2(0.0, 100.0),
            pos2(100.0, 0.0),
        ];
        assert!(!fill_mesh(&bowtie, Color32::RED, rect).indices.is_empty());
    }
    #[test]
    fn storyboard_vector_resize_uses_opposite_pivot_and_modifier_constraints() {
        let bounds = Rect::from_min_max(pos2(0.2, 0.2), pos2(0.6, 0.6));
        let transform = resize_transform(bounds, 4, pos2(0.8, 0.9), egui::Modifiers::NONE);
        let pivot = transform * point([0.2, 0.2]);
        assert!((pivot.x - 0.2).abs() < 0.000001 && (pivot.y - 0.2).abs() < 0.000001);
        let transform = resize_transform(bounds, 4, pos2(0.8, 0.9), egui::Modifiers::SHIFT);
        let coefficients = transform.as_coeffs();
        assert!((coefficients[0] - coefficients[3]).abs() < 0.000001);
        let transform = resize_transform(bounds, 4, pos2(0.8, 0.9), egui::Modifiers::ALT);
        let pivot = transform * point([0.4, 0.4]);
        assert!((pivot.x - 0.4).abs() < 0.000001 && (pivot.y - 0.4).abs() < 0.000001);
    }
    #[test]
    fn storyboard_vector_pencil_smoothing_reduces_noise_and_preserves_endpoints() {
        let mut shape = VectorShape {
            points: (0..200)
                .map(|i| [i as f32 / 250.0, 0.4 + (i as f32 * 0.1).sin() * 0.03])
                .collect(),
            ..Default::default()
        };
        let first = shape.points[0];
        let last = *shape.points.last().unwrap();
        smooth_pencil(&mut shape, 0.6);
        assert_eq!(shape.tool, DrawingTool::Bezier);
        assert!(shape.points.len() < 50);
        assert_eq!(shape.points[0], first);
        assert_eq!(*shape.points.last().unwrap(), last);
        assert_eq!(shape.points.len(), shape.handles.len());
        assert!(path(&shape).is_finite());
    }
    #[test]
    fn storyboard_vector_multi_selection_duplicate_and_nudge_keep_originals_intact() {
        let original = vec![rectangle(), rectangle()];
        let mut editor = DrawingEditor::default();
        editor.select(2, 0, false);
        editor.select(2, 1, true);
        let duplicated = editor.duplicate(&original);
        assert_eq!(duplicated.len(), 4);
        assert_eq!(duplicated[..2], original);
        assert_eq!(editor.selection, vec![2, 3]);
        let moved = editor.nudge(&duplicated, vec2(10.0, -10.0));
        assert_eq!(moved[..2], original);
        assert!(bounds(&moved[2]).left() > bounds(&duplicated[2]).left());
        assert_eq!(editor.delete(&moved), original);
    }
    #[test]
    fn storyboard_vector_inserted_anchor_preserves_the_exact_cubic_and_can_be_deleted() {
        let mut shape = VectorShape {
            tool: DrawingTool::Bezier,
            points: vec![[0.1, 0.5], [0.9, 0.5]],
            handles: vec![
                BezierHandles {
                    incoming: None,
                    outgoing: Some([0.3, 0.1]),
                    smooth: true,
                },
                BezierHandles {
                    incoming: Some([0.7, 0.9]),
                    outgoing: None,
                    smooth: true,
                },
            ],
            ..Default::default()
        };
        let original = path(&shape);
        let rect = Rect::from_min_size(Pos2::ZERO, REFERENCE);
        let inserted = insert_anchor(&mut shape, rect, pos2(320.0, 180.0)).unwrap();
        assert_eq!(inserted, 1);
        assert_eq!(shape.points.len(), 3);
        let original_curve = original.segments().next().unwrap();
        let segments: Vec<_> = path(&shape).segments().collect();
        for i in 0..=20 {
            let t = i as f64 / 20.0;
            let expected = original_curve.eval(t);
            let actual = if t <= 0.5 {
                segments[0].eval(t * 2.0)
            } else {
                segments[1].eval((t - 0.5) * 2.0)
            };
            assert!(expected.distance(actual) < 0.00001);
        }
        let mut editor = DrawingEditor::default();
        editor.select(2, 0, false);
        editor.node = Some((0, 1));
        let deleted = editor.delete_node(&[shape]).unwrap();
        assert_eq!(deleted[0].points.len(), 2);
    }
    #[test]
    fn storyboard_vector_svg_preserves_curves_styles_and_layer_order_and_omits_hidden_layers() {
        let mut visible = rectangle();
        visible.opacity = 0.4;
        make_editable(&mut visible);
        let mut hidden = rectangle();
        hidden.hidden = true;
        hidden.color = Color(255, 0, 0);
        let export = svg(&[visible, hidden]);
        assert!(export.contains("viewBox=\"0 0 640 360\""));
        assert!(export.contains("opacity=\"0.4\""));
        assert!(export.contains(" C") || export.contains("C"));
        assert_eq!(export.matches("<path ").count(), 1);
        assert!(!export.contains("#ff0000"));
        let mut arrow = rectangle();
        arrow.tool = DrawingTool::Arrow;
        arrow.fill = None;
        make_editable(&mut arrow);
        assert!(arrow.arrow_end);
        assert_eq!(svg(&[arrow]).matches("<path ").count(), 2);
    }
    #[test]
    fn storyboard_vector_zoom_and_space_pan_change_the_view_without_editing_artwork() {
        fn render(
            editor: &mut DrawingEditor,
            ctx: &egui::Context,
            shot: &StoryboardShot,
            events: Vec<egui::Event>,
            time: f64,
        ) -> Output {
            let mut result = None;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    time: Some(time),
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
                    ..Default::default()
                },
                |ui| {
                    result = Some(editor.show(
                        ui,
                        shot,
                        640.0,
                        Options {
                            background: Color32::WHITE,
                            tool: Tool::Select,
                            color: [0, 0, 0],
                            fill: None,
                            width: 3.0,
                            opacity: 1.0,
                            smoothing: 0.6,
                            snap: true,
                            grid: false,
                        },
                    ));
                },
            );
            output.textures_delta.clear();
            result.unwrap()
        }
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        let mut editor = DrawingEditor::default();
        let shot = StoryboardShot {
            id: 2,
            action: String::new(),
            dialogue: String::new(),
            shapes: vec![rectangle()],
        };
        let rect = render(&mut editor, &ctx, &shot, vec![], 0.0).rect;
        render(&mut editor, &ctx, &shot, vec![], 0.01);
        let pointer = rect.center();
        render(
            &mut editor,
            &ctx,
            &shot,
            vec![
                egui::Event::PointerMoved(pointer),
                egui::Event::ModifiersChanged(egui::Modifiers::CTRL),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, 120.0),
                    modifiers: egui::Modifiers::CTRL,
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Unknown,
                },
            ],
            0.1,
        );
        assert!(editor.zoom > 1.0);
        let previous = editor.pan;
        render(
            &mut editor,
            &ctx,
            &shot,
            vec![
                egui::Event::ModifiersChanged(egui::Modifiers::NONE),
                egui::Event::Key {
                    key: egui::Key::Space,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                },
                egui::Event::PointerButton {
                    pos: pointer,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            0.2,
        );
        let moved = render(
            &mut editor,
            &ctx,
            &shot,
            vec![egui::Event::PointerMoved(pointer + vec2(60.0, 20.0))],
            0.3,
        );
        assert!((editor.pan - previous - vec2(60.0, 20.0)).length() < 0.1);
        assert!(moved.shapes.is_none());
    }
}
