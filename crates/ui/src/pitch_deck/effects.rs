use super::*;

pub(super) fn description(kind: PitchDeckOverlayKind) -> &'static str {
    use PitchDeckOverlayKind::*;
    match kind {
        Aurora => "Blend two pools of color across opposite corners.",
        Gradient => "Fade into a tint toward the bottom of the slide.",
        Spotlight => "Lift the center with a soft pool of light.",
        LightLeak => "Let warm light spill in from the upper-left edge.",
        Vignette => "Shade the edges to draw attention toward the center.",
        TextScrim => "Darken the lower part of the slide behind captions or titles.",
        Matte => "Unify the slide with an even wash of color.",
        Grain => "Add fine film grain.",
        Halftone => "Fade a staggered print-dot pattern across the slide.",
        Scanlines => "Lay fine horizontal lines over the image.",
    }
}

pub(super) fn detail_label(kind: PitchDeckOverlayKind) -> Option<&'static str> {
    use PitchDeckOverlayKind::*;
    Some(match kind {
        Aurora | LightLeak => "Spread",
        Gradient => "Falloff",
        Spotlight => "Size",
        Vignette => "Center size",
        TextScrim => "Coverage",
        Grain => "Grain size",
        Halftone => "Dot size",
        Scanlines => "Spacing",
        Matte => return None,
    })
}

pub(super) fn paint_preview(painter: &egui::Painter, rect: Rect, overlay: PitchDeckOverlay) {
    use PitchDeckOverlayKind::*;
    let kind = overlay.kind;
    let painter = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    let (sky, horizon, sun, ridge, shore) = match kind {
        Aurora | Gradient | Spotlight | LightLeak => (
            [19, 32, 51],
            [91, 124, 143],
            [183, 208, 217],
            [40, 60, 81],
            [17, 31, 45],
        ),
        _ => (
            [113, 140, 159],
            [218, 202, 181],
            [246, 230, 202],
            [148, 157, 163],
            [112, 126, 136],
        ),
    };
    let rgb = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
    let point = |x, y| rect.min + vec2(x * rect.width(), y * rect.height());
    paint_field(&painter, rect, 1, 8, |p| {
        rgb(sky).lerp_to_gamma(rgb(horizon), p.y)
    });
    painter.circle_filled(point(0.67, 0.42), rect.height() * 0.23, rgb(sun));
    for (points, fill) in [
        (
            [point(0.02, 1.0), point(0.62, 0.48), point(1.24, 1.0)],
            ridge,
        ),
        (
            [point(-0.52, 1.0), point(0.17, 0.54), point(1.22, 1.0)],
            shore,
        ),
    ] {
        painter.add(egui::Shape::convex_polygon(
            points.to_vec(),
            rgb(fill),
            Stroke::NONE,
        ));
    }
    paint_layers(&painter, rect, &[overlay], true);
    if kind == TextScrim {
        for (y, width) in [(0.76, 0.26), (0.84, 0.17)] {
            painter.rect_filled(
                Rect::from_min_size(point(0.10, y), vec2(rect.width() * width, 1.5)),
                1.0,
                Color32::from_white_alpha(205),
            );
        }
    }
}

pub(super) fn paint_layers(
    painter: &egui::Painter,
    rect: Rect,
    overlays: &[PitchDeckOverlay],
    small: bool,
) {
    use PitchDeckOverlayKind::*;
    if !rect.is_positive() || !painter.clip_rect().intersects(rect) {
        return;
    }
    for &overlay in overlays {
        if overlay.opacity <= 0.0 {
            continue;
        }
        match overlay.kind {
            Grain => paint_grain(painter, rect, overlay, small),
            Halftone => paint_halftone(painter, rect, overlay, small),
            Scanlines => paint_scanlines(painter, rect, overlay, small),
            Matte => {
                painter.rect_filled(rect, 0.0, tone(overlay, Vec2::ZERO));
            }
            Gradient | TextScrim => {
                paint_field(painter, rect, 1, 24, |p| tone(overlay, p));
            }
            _ => {
                let columns = if small { 16 } else { 32 };
                let rows = if small { 9 } else { 18 };
                paint_field(painter, rect, columns, rows, |p| tone(overlay, p));
            }
        };
    }
}

// Sample the same broad color treatments under template text when choosing its ink.
pub(super) fn background_at(base: Color32, overlays: &[PitchDeckOverlay], p: Vec2) -> Color32 {
    overlays
        .iter()
        .fold(base, |base, &overlay| base.blend(tone(overlay, p)))
}

fn tone(overlay: PitchDeckOverlay, p: Vec2) -> Color32 {
    use PitchDeckOverlayKind::*;
    let color = overlay.color;
    let spread = 0.55 + 0.9 * overlay.detail;
    let (tint, alpha) = match overlay.kind {
        Gradient => (color, smoothstep(p.y.powf(0.5 + overlay.detail))),
        Vignette => {
            let distance = ((p - vec2(0.5, 0.5)) * vec2(2.0, 2.0)).length();
            let center = 0.10 + 0.44 * overlay.detail;
            (color, smoothstep((distance - center) / (1.37 - center)))
        }
        LightLeak => {
            let distance = ((p - vec2(-0.08, 0.04)) * vec2(1.45, 1.0)).length();
            (color, smoothstep(1.0 - distance / spread) * 0.92)
        }
        Spotlight => {
            let distance = ((p - vec2(0.55, 0.42)) * vec2(1.6, 1.0)).length();
            (color, smoothstep(1.0 - distance / spread) * 0.88)
        }
        Aurora => {
            let cool =
                smoothstep(1.0 - ((p - vec2(0.01, 0.04)) * vec2(1.25, 1.0)).length() / spread);
            let warm =
                smoothstep(1.0 - ((p - vec2(0.94, 0.96)) * vec2(1.05, 1.1)).length() / spread);
            let [r, g, b] = color;
            let primary = Color32::from_rgb(r, g, b);
            let secondary = primary.lerp_to_gamma(Color32::from_rgb(75, 221, 214), 0.78);
            let tint = secondary.lerp_to_gamma(primary, warm / (cool + warm).max(f32::EPSILON));
            let [r, g, b, _] = tint.to_array();
            ([r, g, b], cool + warm)
        }
        TextScrim => {
            let start = 0.72 * (1.0 - overlay.detail).powi(2);
            (color, smoothstep((p.y - start) / (1.0 - start)))
        }
        Matte => (color, 1.0),
        Grain | Halftone | Scanlines => return Color32::TRANSPARENT,
    };
    overlay_color(tint, (alpha * overlay.opacity).clamp(0.0, 1.0))
}

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn overlay_color([r, g, b]: [u8; 3], alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, (alpha * 255.0).round() as u8)
}

fn paint_field(
    painter: &egui::Painter,
    rect: Rect,
    columns: u32,
    rows: u32,
    sample: impl Fn(Vec2) -> Color32,
) {
    let mut mesh = egui::Mesh::default();
    mesh.reserve_vertices(((columns + 1) * (rows + 1)) as usize);
    mesh.reserve_triangles((columns * rows * 2) as usize);
    for row in 0..=rows {
        for column in 0..=columns {
            let p = vec2(column as f32 / columns as f32, row as f32 / rows as f32);
            mesh.colored_vertex(rect.min + p * rect.size(), sample(p));
            if row < rows && column < columns {
                let tl = row * (columns + 1) + column;
                let bl = tl + columns + 1;
                mesh.add_triangle(tl, tl + 1, bl);
                mesh.add_triangle(tl + 1, bl + 1, bl);
            }
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

fn paint_grain(painter: &egui::Painter, rect: Rect, overlay: PitchDeckOverlay, small: bool) {
    let ctx = painter.ctx();
    let id = egui::Id::unique(("pitch-deck-film-grain", small));
    let size = if small { [216, 122] } else { [1536, 864] };
    let cached = ctx.data(|data| data.get_temp::<TextureHandle>(id));
    let texture = cached.unwrap_or_else(|| {
        let mut seed = 0x42ba_2e19_u32;
        let pixels = (0..size[0] * size[1])
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let amount = (seed >> 24) as f32 / 255.0;
                let luminance = if seed & 1 == 0 { 255 } else { 0 };
                overlay_color([luminance; 3], amount * amount * 0.68)
            })
            .collect();
        let texture = ctx.load_texture(
            "pitch-deck-film-grain",
            egui::ColorImage::new(size, pixels),
            TextureOptions::LINEAR,
        );
        ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
        texture
    });
    let [r, g, b] = overlay.color;
    let inset =
        Vec2::splat(overlay.detail / 3.0) + vec2(0.5 / size[0] as f32, 0.5 / size[1] as f32);
    painter.image(
        texture.id(),
        rect,
        Rect::from_min_max(egui::Pos2::ZERO + inset, pos2(1.0, 1.0) - inset),
        Color32::from_rgb(r, g, b).gamma_multiply(overlay.opacity),
    );
}

fn paint_halftone(painter: &egui::Painter, rect: Rect, overlay: PitchDeckOverlay, small: bool) {
    let spacing = rect.width() / if small { 24.0 } else { 60.0 };
    let columns = (rect.width() / spacing).ceil() as usize;
    let rows = (rect.height() / spacing).ceil() as usize;
    let color = overlay_color(overlay.color, overlay.opacity * 0.84);
    let dot_scale = 0.45 + 1.1 * overlay.detail;
    for row in 0..rows {
        for column in 0..columns {
            let x = (column as f32 + 0.25 + (row % 2) as f32 * 0.5) * spacing;
            let y = (row as f32 + 0.5) * spacing;
            let weight = smoothstep(0.34 * x / rect.width() + 0.83 * y / rect.height());
            painter.circle_filled(
                rect.min + vec2(x, y),
                spacing * (0.08 + 0.23 * weight) * dot_scale,
                color,
            );
        }
    }
}

fn paint_scanlines(painter: &egui::Painter, rect: Rect, overlay: PitchDeckOverlay, small: bool) {
    let nominal_count = if small { 20.0 } else { 94.0 };
    let count = (nominal_count / (0.6 + 0.8 * overlay.detail)).round() as usize;
    let spacing = rect.height() / count as f32;
    let color = overlay_color(overlay.color, overlay.opacity * 0.56);
    for line in 0..count {
        let top = rect.top() + (line as f32 + 0.5) * spacing;
        painter.rect_filled(
            Rect::from_min_size(pos2(rect.left(), top), vec2(rect.width(), spacing * 0.22)),
            0.0,
            color,
        );
    }
}
