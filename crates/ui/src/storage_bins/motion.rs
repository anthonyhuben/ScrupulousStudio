use super::{StorageBinDrag, StorageBinSource};
use crate::{Id, MultiSelection, ScriptApp, writing::VisibleParagraph};
use egui::{Color32, FontId, LayerId, Order, Pos2, Rect, Stroke, StrokeKind, Vec2, vec2};
use scrupulous_studio_doc::Document;

const LIFT_SECONDS: f64 = 0.10;
const LAND_SECONDS: f64 = 0.27;
const PADDING: Vec2 = vec2(10.0, 6.0);

pub(crate) struct StorageBinMotion {
    drag: StorageBinDrag,
    text: String,
    lifted_at: f64,
    landing: Option<Landing>,
}

struct Landing {
    destination: LandingDestination,
    generation: u64,
    released_at: f64,
    pointer: Pos2,
    target: Option<Rect>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LandingDestination {
    Card(Id),
    Script { paragraph: Id, offset: usize },
}

impl ScriptApp {
    pub(super) fn start_storage_bin_drag(&mut self, ctx: &egui::Context, drag: StorageBinDrag) {
        egui::DragAndDrop::set_payload(ctx, drag);
        self.storage_bin_motion = None;
        if ctx.style_of(ctx.theme()).animation_time <= 0.0 {
            return;
        }
        let doc = &self.session.document;
        let text = match drag.source {
            StorageBinSource::Selection(selection) => selection_preview(doc, selection),
            StorageBinSource::Card(id) => doc
                .storage_bins
                .iter()
                .find(|bin| bin.id == id)
                .and_then(|bin| {
                    preview_text(
                        bin.blocks
                            .iter()
                            .flat_map(|block| block.text.chars().chain(std::iter::once('\n'))),
                    )
                }),
        };
        self.storage_bin_motion = text.map(|text| StorageBinMotion {
            drag,
            text,
            lifted_at: ctx.input(|i| i.time),
            landing: None,
        });
    }

    pub(super) fn land_storage_bin_preview(
        &mut self,
        ctx: &egui::Context,
        pointer: Pos2,
        destination: LandingDestination,
    ) {
        if let Some(motion) = &mut self.storage_bin_motion {
            motion.landing = Some(Landing {
                destination,
                generation: self.session.generation,
                released_at: ctx.input(|i| i.time),
                pointer,
                target: None,
            });
        }
    }

    pub(super) fn locate_storage_bin_card_landing(&mut self, shelf: Rect, cards: &[(Id, Rect)]) {
        if let Some(landing) = self
            .storage_bin_motion
            .as_mut()
            .and_then(|motion| motion.landing.as_mut())
            && let LandingDestination::Card(card) = landing.destination
        {
            landing.target = cards
                .iter()
                .find(|(id, _)| *id == card)
                .map(|(_, rect)| rect.intersect(shelf))
                .filter(|rect| rect.is_positive());
        }
    }

    pub(super) fn locate_storage_bin_script_landing(
        &mut self,
        clip: Rect,
        paragraphs: &[VisibleParagraph],
    ) {
        if let Some(landing) = self
            .storage_bin_motion
            .as_mut()
            .and_then(|motion| motion.landing.as_mut())
            && let LandingDestination::Script { paragraph, offset } = landing.destination
        {
            landing.target = script_caret_rect(paragraphs, paragraph, offset)
                .filter(|caret| clip.contains(caret.center()));
        }
    }

    pub(super) fn storage_bin_card_opacity(&self, ctx: &egui::Context, card: Id) -> f32 {
        let Some(motion) = &self.storage_bin_motion else {
            return 1.0;
        };
        if motion.drag.document != self.active_document
            || ctx.style_of(ctx.theme()).animation_time <= 0.0
        {
            return 1.0;
        }
        match &motion.landing {
            Some(landing)
                if landing.destination == LandingDestination::Card(card)
                    && landing.generation == self.session.generation =>
            {
                let t = phase(ctx.input(|i| i.time) - landing.released_at, LAND_SECONDS);
                0.20 + 0.80 * smoothstep((t - 0.24) / 0.64)
            }
            None if motion.drag.source == StorageBinSource::Card(card)
                && self.storage_bin_payload(ctx) == Some(motion.drag)
                && ctx.input(|input| input.pointer.primary_down()) =>
            {
                0.48
            }
            _ => 1.0,
        }
    }

    pub(crate) fn paint_storage_bin_motion(&mut self, ctx: &egui::Context) {
        let Some(motion) = &self.storage_bin_motion else {
            return;
        };
        let now = ctx.input(|i| i.time);
        if !self.storage_bins_active()
            || motion.drag.document != self.active_document
            || ctx.style_of(ctx.theme()).animation_time <= 0.0
            || motion.landing.as_ref().is_some_and(|landing| {
                phase(now - landing.released_at, LAND_SECONDS) >= 1.0
                    || landing.generation != self.session.generation
            })
        {
            self.storage_bin_motion = None;
            return;
        }

        let (pointer, lifted_until) = if let Some(landing) = &motion.landing {
            (landing.pointer, landing.released_at)
        } else if self.storage_bin_payload(ctx) == Some(motion.drag)
            && ctx.input(|i| i.pointer.primary_down())
            && let Some(pointer) = ctx.pointer_interact_pos()
        {
            (pointer, now)
        } else {
            self.storage_bin_motion = None;
            return;
        };

        let bounds = ctx.content_rect().shrink(6.0);
        let width = (bounds.width() - PADDING.x * 2.0).min(190.0);
        if width < 20.0 {
            return;
        }
        let palette = self.palette().sidebar();
        let mut painter = ctx.layer_painter(LayerId::new(
            Order::Foreground,
            egui::Id::unique("storage-bin-motion"),
        ));
        let mut job = egui::text::LayoutJob::simple(
            motion.text.clone(),
            FontId::proportional(13.0),
            palette.ink,
            width,
        );
        job.wrap.max_rows = 2;
        let galley = painter.layout_job(job);
        let size = galley.size() + PADDING * 2.0;
        let lift = smoothstep(phase(lifted_until - motion.lifted_at, LIFT_SECONDS));
        let mut top_left = egui::pos2(
            (pointer.x + 14.0).clamp(bounds.left(), (bounds.right() - size.x).max(bounds.left())),
            (pointer.y + 16.0 - 7.0 * lift)
                .clamp(bounds.top(), (bounds.bottom() - size.y).max(bounds.top())),
        );
        let mut opacity = 0.82 + 0.18 * lift;
        if let Some(landing) = &motion.landing {
            let t = phase(now - landing.released_at, LAND_SECONDS);
            if let Some(target) = landing.target {
                let settle = 1.0 - (1.0 - t).powi(3);
                let highlight = smoothstep((t - 0.32) / 0.30) * (1.0 - t);
                let stroke = Stroke::new(2.0, palette.accent.gamma_multiply(highlight));
                let destination = match landing.destination {
                    LandingDestination::Card(_) => {
                        painter.rect_stroke(target, 5, stroke, StrokeKind::Inside);
                        target.center_top() + vec2(-size.x * 0.5 - 12.0, 2.0)
                    }
                    LandingDestination::Script { .. } => {
                        painter.vline(target.min.x, target.y_range(), stroke);
                        target.left_top() - PADDING
                    }
                };
                let arc = (std::f32::consts::PI * t).sin() * 12.0;
                top_left = top_left.lerp(destination, settle) - vec2(0.0, arc);
            }
            opacity *= 1.0 - smoothstep((t - 0.20) / 0.73);
        }

        painter.set_opacity(opacity);
        let rect = Rect::from_min_size(top_left, size);
        let shadow = egui::epaint::Shadow {
            offset: [0, 4],
            blur: 12,
            spread: 0,
            color: Color32::from_black_alpha(90),
        };
        painter.add(shadow.as_shape(rect, 7));
        painter.rect(
            rect,
            7,
            palette.lane,
            Stroke::new(1.0, palette.accent),
            StrokeKind::Inside,
        );
        painter.galley(rect.min + PADDING, galley, palette.ink);
        if motion.landing.is_some() || lift < 1.0 {
            ctx.request_repaint();
        }
    }
}

pub(super) fn script_caret_rect(
    paragraphs: &[VisibleParagraph],
    id: Id,
    offset: usize,
) -> Option<Rect> {
    let (_, _, origin, galley, len) = paragraphs.iter().find(|(pid, ..)| *pid == id)?;
    Some(
        galley
            .pos_from_cursor(egui::text::CCursor::new(offset.min(*len)))
            .translate(origin.to_vec2()),
    )
}

fn selection_preview(doc: &Document, selection: MultiSelection) -> Option<String> {
    let (first, start, last, end) = selection.ordered(doc)?;
    let first = doc.index(first)?;
    let last = doc.index(last)?;
    preview_text(
        doc.paragraphs[first..=last]
            .iter()
            .enumerate()
            .flat_map(|(offset, paragraph)| {
                let from = if offset == 0 { start } else { 0 };
                let to = if first + offset == last {
                    end
                } else {
                    usize::MAX
                };
                paragraph
                    .text
                    .chars()
                    .skip(from)
                    .take(to.saturating_sub(from))
                    .chain(std::iter::once('\n'))
            }),
    )
}

fn preview_text(chars: impl Iterator<Item = char>) -> Option<String> {
    let text: String = chars.take(240).collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn phase(elapsed: f64, duration: f64) -> f32 {
    (elapsed / duration).clamp(0.0, 1.0) as f32
}

fn smoothstep(value: f32) -> f32 {
    let t = value.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
