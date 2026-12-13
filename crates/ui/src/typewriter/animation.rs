use egui::{
    Color32, Context, Event, Galley, ImeEvent, Key, Rect, Shape, Ui, layers::ShapeIdx,
    text::CCursor, vec2,
};
use scrupulous_studio_doc::Id;
use std::sync::Arc;

const INK_SECONDS: f64 = 0.24;
const MAX_GLYPHS: usize = 24;

#[derive(Default)]
pub(crate) struct TypingAnimation {
    enabled: bool,
    document: Id,
    pub generation: u64,
    paragraph: Option<Id>,
    glyphs: Vec<TypedGlyph>,
}

struct TypedGlyph {
    index: usize,
    character: char,
    time: f64,
}

pub(crate) struct TypingFrame {
    paint_start: ShapeIdx,
    input: Option<TypingInput>,
}

struct TypingInput {
    characters: Vec<char>,
    previous_len: usize,
}

impl TypingAnimation {
    pub(crate) fn begin_frame(
        &mut self,
        ctx: &Context,
        enabled: bool,
        document: Id,
        generation: u64,
    ) {
        self.enabled = enabled && ctx.style_of(ctx.theme()).animation_time > 0.0;
        if !self.enabled || self.document != document || self.generation != generation {
            self.glyphs.clear();
            self.paragraph = None;
        }
        self.document = document;
        self.generation = generation;
        if !self.glyphs.is_empty() {
            let now = ctx.input(|input| input.time);
            self.glyphs
                .retain(|glyph| (0.0..INK_SECONDS).contains(&(now - glyph.time)));
        }
    }

    pub(crate) fn capture(
        &self,
        ui: &Ui,
        paragraph: Id,
        text: &str,
        focused: bool,
    ) -> Option<TypingFrame> {
        if !self.enabled || !ui.is_enabled() {
            return None;
        }
        let input = if focused {
            TypingInput::read(ui, text)
        } else {
            None
        };
        if input.is_none() && (self.paragraph != Some(paragraph) || self.glyphs.is_empty()) {
            return None;
        }
        let paint_start = ui.ctx().graphics(|layers| {
            layers
                .get(ui.layer_id())
                .map_or(ShapeIdx(0), |list| list.next_idx())
        });
        Some(TypingFrame { paint_start, input })
    }

    pub(crate) fn paint(
        &mut self,
        ui: &Ui,
        paragraph: Id,
        output: &egui::text_edit::TextEditOutput,
        frame: TypingFrame,
    ) {
        let now = ui.input(|input| input.time);
        let typed = frame.input.and_then(|input| input.applied_range(output));
        if let Some((start, removed, characters)) = typed {
            if self.paragraph != Some(paragraph) {
                self.glyphs.clear();
                self.paragraph = Some(paragraph);
            }
            let previous_end = start + removed;
            self.glyphs.retain_mut(|glyph| {
                if (start..previous_end).contains(&glyph.index) {
                    return false;
                }
                if glyph.index >= previous_end {
                    glyph.index = glyph.index - removed + characters.len();
                }
                true
            });
            self.glyphs.extend(
                characters
                    .into_iter()
                    .enumerate()
                    .filter_map(|(i, character)| {
                        (!character.is_whitespace() && !character.is_control()).then_some(
                            TypedGlyph {
                                index: start + i,
                                character,
                                time: now,
                            },
                        )
                    }),
            );
            let excess = self.glyphs.len().saturating_sub(MAX_GLYPHS);
            self.glyphs.drain(..excess);
        } else if output.response.changed() && self.paragraph == Some(paragraph) {
            self.glyphs.clear();
        }

        if self.paragraph != Some(paragraph) || self.glyphs.is_empty() {
            return;
        }
        // Change only the painted glyphs. TextEdit keeps its original galley for
        // cursor placement, selection, hit testing, and the next edit.
        let painted = ui.ctx().graphics_mut(|layers| {
            let Some(list) = layers.get_mut(ui.layer_id()) else {
                return false;
            };
            let text_index = list
                .all_entries()
                .enumerate()
                .skip(frame.paint_start.0)
                .find_map(|(index, entry)| match &entry.shape {
                    Shape::Text(text) if Arc::ptr_eq(&text.galley, &output.galley) => {
                        Some(ShapeIdx(index))
                    }
                    _ => None,
                });
            let Some(index) = text_index else {
                return false;
            };
            let mut painted = false;
            list.mutate_shape(index, |entry| {
                if let Shape::Text(text) = &mut entry.shape {
                    for glyph in &self.glyphs {
                        let age = ((now - glyph.time) / INK_SECONDS) as f32;
                        painted |= strike_glyph(&mut text.galley, text.fallback_color, glyph, age);
                    }
                }
            });
            painted
        });
        if painted {
            ui.ctx().request_repaint();
        }
    }
}

impl TypingInput {
    fn read(ui: &Ui, previous: &str) -> Option<Self> {
        ui.input(|input| {
            let mut characters = Vec::new();
            for event in &input.events {
                let text = match event {
                    Event::Text(text) | Event::Ime(ImeEvent::Commit(text)) => text,
                    Event::Paste(_)
                    | Event::Cut
                    | Event::Ime(ImeEvent::DeleteSurrounding { .. }) => return None,
                    Event::Key {
                        key: Key::Backspace | Key::Delete,
                        pressed: true,
                        ..
                    } => return None,
                    _ => continue,
                };
                for character in text.chars() {
                    if characters.len() == MAX_GLYPHS {
                        return None;
                    }
                    characters.push(character);
                }
            }
            (!characters.is_empty()).then(|| Self {
                characters,
                previous_len: previous.chars().count(),
            })
        })
    }

    fn applied_range(
        self,
        output: &egui::text_edit::TextEditOutput,
    ) -> Option<(usize, usize, Vec<char>)> {
        if !output.response.has_focus() || !output.response.changed() {
            return None;
        }
        let range = output.cursor_range?;
        if !range.is_empty() {
            return None;
        }
        let end = range.primary.index.0;
        let start = end.checked_sub(self.characters.len())?;
        let text = output.galley.text();
        let mut chars = text.chars();
        if !chars
            .by_ref()
            .skip(start)
            .take(self.characters.len())
            .eq(self.characters.iter().copied())
        {
            return None;
        }
        let len = end + chars.count();
        let removed = (self.previous_len + self.characters.len()).checked_sub(len)?;
        (start + removed <= self.previous_len).then_some((start, removed, self.characters))
    }
}

fn strike_glyph(galley: &mut Arc<Galley>, fallback: Color32, typed: &TypedGlyph, age: f32) -> bool {
    let cursor = CCursor {
        prefer_next_row: true,
        ..CCursor::new(typed.index)
    };
    let layout = galley.layout_from_cursor(cursor);
    let Some(placed) = galley.rows.get(layout.row) else {
        return false;
    };
    let Some(glyph) = placed.glyphs.get(layout.column.0) else {
        return false;
    };
    if glyph.uv_rect.is_nothing()
        || glyph.is_color
        || !glyph.chr.eq_ignore_ascii_case(&typed.character)
    {
        return false;
    }
    let first = glyph.first_vertex as usize;
    let Some(quad) = placed.visuals.mesh.vertices.get(first..first + 4) else {
        return false;
    };
    let color = if quad[0].color == Color32::PLACEHOLDER {
        fallback
    } else {
        quad[0].color
    };
    if color.a() == 0 {
        return false;
    }

    let center = Rect::from_points(&[quad[0].pos, quad[1].pos, quad[2].pos, quad[3].pos]).center();
    let galley = Arc::make_mut(galley);
    let placed = &mut galley.rows[layout.row];
    let row = Arc::make_mut(&mut placed.row);
    let mesh = &mut row.visuals.mesh;
    let quad = &mut mesh.vertices[first..first + 4];
    let mut spread = [quad[0], quad[1], quad[2], quad[3]];
    let px = galley.pixels_per_point.recip();
    let impact = (1.0 - age * 3.3).max(0.0).powi(2);
    let remaining = (1.0 - age).max(0.0);
    let wet = remaining * (0.65 + 0.35 * remaining);
    // Seat the strike first, then let the offset ribbon impression fade.
    for vertex in quad {
        vertex.pos += (vertex.pos - center) * (0.12 * impact) - vec2(0.0, 1.35 * px * impact);
        vertex.color = color.gamma_multiply(1.0 - 0.15 * impact);
    }
    for vertex in &mut spread {
        vertex.pos += (vertex.pos - center) * (0.21 * wet) + vec2(0.85, 0.65) * px * wet;
        vertex.color = color.gamma_multiply(0.45 * wet);
    }
    let base = mesh.vertices.len() as u32;
    mesh.vertices.extend(spread);
    mesh.add_triangle(base, base + 1, base + 2);
    mesh.add_triangle(base + 2, base + 1, base + 3);
    row.visuals.mesh_bounds = row.visuals.mesh_bounds.union(mesh.calc_bounds());
    galley.mesh_bounds = galley
        .mesh_bounds
        .union(row.visuals.mesh_bounds.translate(placed.pos.to_vec2()));
    galley.num_vertices += 4;
    galley.num_indices += 6;
    true
}
