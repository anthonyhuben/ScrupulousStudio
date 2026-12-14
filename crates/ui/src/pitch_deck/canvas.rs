use super::formatting::CanvasText;
use super::*;
use scrupulous_studio_doc::TextStyle;
use std::{cell::RefCell, sync::Arc};

pub(super) const ASPECT: f32 = 16.0 / 9.0;

pub(super) struct SlideComposition {
    pub photo: Option<Rect>,
    pub text: Rect,
    pub align: egui::Align,
    pub title_size: f32,
}

// Shared by the canvas, the layout gallery, thumbnails, and the slideshow.
pub(super) fn composition(rect: Rect, layout: PitchDeckLayout, beat: bool) -> SlideComposition {
    use PitchDeckLayout::*;

    let region = |left, top, right, bottom| {
        Rect::from_min_max(
            rect.min + vec2(left * rect.width(), top * rect.height()),
            rect.min + vec2(right * rect.width(), bottom * rect.height()),
        )
    };
    let (photo, text, centered, title_size) = if beat {
        (None, region(0.1, 0.34, 0.9, 0.89), true, 40.0)
    } else {
        match layout {
            Split => (
                Some(region(0.54, 0.0, 1.0, 1.0)),
                region(0.04, 0.07, 0.50, 0.94),
                false,
                32.0,
            ),
            ImageLeft => (
                Some(region(0.0, 0.0, 0.46, 1.0)),
                region(0.51, 0.07, 0.96, 0.94),
                false,
                32.0,
            ),
            FullBleed => (Some(rect), region(0.06, 0.53, 0.94, 0.94), false, 34.0),
            TitleCard => (
                Some(region(0.0, 0.0, 1.0, 0.58)),
                region(0.05, 0.61, 0.95, 0.96),
                true,
                34.0,
            ),
            TextOnly => (None, region(0.08, 0.12, 0.92, 0.91), false, 40.0),
            CenteredText => (None, region(0.1, 0.33, 0.9, 0.88), true, 48.0),
            Blank => (None, Rect::NOTHING, false, 0.0),
        }
    };
    SlideComposition {
        photo,
        text,
        align: if centered {
            egui::Align::Center
        } else {
            egui::Align::Min
        },
        title_size,
    }
}

pub(super) struct CanvasField {
    pub rect: Rect,
    pub font: egui::FontId,
    pub ink: Color32,
    pub align: egui::Align,
}

impl CanvasField {
    fn galley(
        &self,
        ui: &egui::Ui,
        text: &str,
        runs: &[PitchDeckTextRun],
        width: f32,
    ) -> Arc<egui::Galley> {
        let mut job =
            egui::text::LayoutJob::simple(text.into(), self.font.clone(), self.ink, width);
        job.halign = self.align;
        if !runs.is_empty() {
            job.sections.clear();
            let bytes: Vec<_> = text
                .char_indices()
                .map(|(byte, _)| byte)
                .chain([text.len()])
                .collect();
            let byte_range = |start, end| egui::text::ByteIndex(start)..egui::text::ByteIndex(end);
            let mut end = 0;
            for run in runs {
                if end < run.start {
                    job.sections.push(egui::text::LayoutSection {
                        leading_space: 0.0,
                        wrap_indent: 0.0,
                        byte_range: byte_range(bytes[end], bytes[run.start]),
                        format: self.text_format(TextStyle::default()),
                    });
                }
                job.sections.push(egui::text::LayoutSection {
                    leading_space: 0.0,
                    wrap_indent: 0.0,
                    byte_range: byte_range(bytes[run.start], bytes[run.end]),
                    format: self.text_format(run.style),
                });
                end = run.end;
            }
            if bytes[end] < text.len() {
                job.sections.push(egui::text::LayoutSection {
                    leading_space: 0.0,
                    wrap_indent: 0.0,
                    byte_range: byte_range(bytes[end], text.len()),
                    format: self.text_format(TextStyle::default()),
                });
            }
        }
        ui.fonts_mut(|fonts| fonts.layout_job(job))
    }

    fn text_format(&self, style: TextStyle) -> egui::TextFormat {
        let stroke = Stroke::new((self.font.size / 16.0).max(0.5), self.ink);
        egui::TextFormat {
            font_id: if style.bold {
                egui::FontId::new(self.font.size, super::slide_bold_font_family())
            } else {
                self.font.clone()
            },
            color: self.ink,
            italics: style.italic,
            underline: if style.underline {
                stroke
            } else {
                Stroke::NONE
            },
            strikethrough: if style.strikethrough {
                stroke
            } else {
                Stroke::NONE
            },
            ..Default::default()
        }
    }

    pub(super) fn paint(&self, ui: &egui::Ui, text: &str, runs: &[PitchDeckTextRun]) {
        if !text.is_empty() {
            let at = pos2(
                self.align.to_factor() * self.rect.width() + self.rect.left(),
                self.rect.top(),
            );
            ui.painter()
                .with_clip_rect(ui.clip_rect().intersect(self.rect))
                .galley(at, self.galley(ui, text, runs, self.rect.width()), self.ink);
        }
    }
}

impl DeckWorkspace<'_> {
    pub(super) fn paint_slide(
        &mut self,
        ui: &mut egui::Ui,
        slide: &PitchDeckSlide,
        rect: Rect,
        editing: bool,
        small: bool,
    ) {
        let beat = slide.kind == PitchDeckSlideKind::StructureBeat;
        let geometry = composition(rect, slide.layout, beat);
        let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
        let [r, g, b] = slide.background_color;
        let base = Color32::from_rgb(r, g, b);
        let scale = rect.width() / 900.0;
        painter.rect_filled(rect, 0.0, base);
        if editing
            && ui
                .interact(
                    rect,
                    ui.scope_id().with(("slide-background", slide.id)),
                    egui::Sense::click(),
                )
                .clicked()
        {
            self.state.select_object(None);
        }

        if let Some(image) = &slide.background_image {
            self.state.paint_image(
                &painter,
                slide.id,
                true,
                image,
                rect,
                small,
                self.generation,
            );
        }
        let full_bleed = !beat && slide.layout == PitchDeckLayout::FullBleed;
        let title_card = !beat && slide.layout == PitchDeckLayout::TitleCard;
        if let Some(frame) = geometry.photo {
            if let Some(image) = &slide.photo {
                self.state.paint_image(
                    &painter,
                    slide.id,
                    false,
                    image,
                    frame,
                    small,
                    self.generation,
                );
            }
            if title_card && slide.background_image.is_some() {
                painter.rect_filled(
                    Rect::from_min_max(pos2(rect.left(), frame.bottom()), rect.max),
                    0.0,
                    base,
                );
            }
        }
        let dark_overlay = geometry.text.is_positive()
            && (beat || full_bleed || (!title_card && slide.background_image.is_some()));
        if dark_overlay {
            let overlay = if full_bleed || beat {
                rect
            } else {
                geometry.text.expand(12.0 * scale)
            };
            painter.rect_filled(
                overlay,
                0.0,
                Color32::from_black_alpha(if beat { 72 } else { 128 }),
            );
        }
        effects::paint_layers(&painter, rect, &slide.overlays, small);
        let text_sample = if geometry.text.is_positive() {
            pos2(
                geometry.text.center().x,
                geometry.text.top() + 0.24 * geometry.text.height(),
            )
        } else {
            rect.center()
        };
        let [r, g, b, _] = effects::background_at(
            base,
            &slide.overlays,
            (text_sample - rect.min) / rect.size(),
        )
        .to_array();
        let light_base =
            0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b) > 153.0;
        let ink = if light_base && !dark_overlay {
            Color32::from_rgb(26, 32, 44)
        } else {
            Color32::WHITE
        };

        if editing && let Some(frame) = geometry.photo {
            let hit = if full_bleed {
                Rect::from_min_max(
                    rect.min,
                    pos2(rect.right(), geometry.text.top() - 10.0 * scale),
                )
            } else {
                frame
            };
            let photo = ui.interact(
                hit,
                ui.scope_id().with(("deck-photo", slide.id)),
                egui::Sense::click(),
            );
            let label = if slide.photo.is_some() {
                "Replace photo…"
            } else {
                "+ Add photo…"
            };
            photo.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
            if photo.clicked() {
                self.state.select_object(None);
                self.actions
                    .push(DeckAction::File(FileAction::AddPitchDeckPhoto(slide.id)));
            }
            if slide.photo.is_none() || photo.hovered() {
                let border = hit.shrink((12.0 * scale).max(3.0));
                painter.rect_filled(
                    border,
                    4.0,
                    Color32::from_black_alpha(if photo.hovered() { 96 } else { 48 }),
                );
                painter.rect_stroke(
                    border,
                    4.0,
                    Stroke::new(1.0, Color32::from_white_alpha(100)),
                    egui::StrokeKind::Inside,
                );
                painter.text(
                    hit.center(),
                    Align2::CENTER_CENTER,
                    label,
                    slide_font((20.0 * scale).max(12.0)),
                    Color32::WHITE,
                );
            }
            self.controls
                .insert(format!("Pitch Deck Photo {}", slide.id), hit);
            photo.on_hover_cursor(egui::CursorIcon::PointingHand);
        }

        let template_focused = if geometry.text.is_positive() {
            self.template_text(ui, slide, geometry, (ink, base), scale, editing)
        } else {
            if editing && slide.objects.is_empty() {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "Use Insert Object to add text or shapes",
                    slide_font((21.0 * scale).max(10.0)),
                    ink.gamma_multiply(0.75),
                );
            }
            false
        };
        let object_focused = self.slide_objects(ui, slide, rect, editing);
        if editing && !template_focused && !object_focused {
            // Pressing a formatting button can briefly move focus before its click.
            let clicking_format = ui.input(|i| {
                self.state.format_popup.is_some()
                    || (i.pointer.primary_down()
                        && i.pointer.interact_pos().is_some_and(|pos| {
                            self.state
                                .format_toolbar
                                .is_some_and(|group| group.contains(pos))
                                || self
                                    .state
                                    .format_popup
                                    .is_some_and(|popup| popup.contains(pos))
                        }))
            });
            if !clicking_format && !self.state.restore_text_selection {
                self.state.text_selection = None;
            }
        }
    }

    fn template_text(
        &mut self,
        ui: &mut egui::Ui,
        slide: &PitchDeckSlide,
        geometry: SlideComposition,
        (ink, base): (Color32, Color32),
        scale: f32,
        editing: bool,
    ) -> bool {
        let beat = slide.kind == PitchDeckSlideKind::StructureBeat;
        let mut title_field = CanvasField {
            rect: geometry.text,
            font: slide_font(geometry.title_size * scale),
            ink,
            align: geometry.align,
        };
        let gap = 13.0 * scale;
        let title_height = title_field
            .galley(
                ui,
                if slide.title.is_empty() {
                    " "
                } else {
                    &slide.title
                },
                &slide.title_styles,
                title_field.rect.width(),
            )
            .size()
            .y;
        let title_height = title_height.min(geometry.text.height() * 0.60);
        title_field.rect.max.y = title_field.rect.top() + title_height + 3.0 * scale;
        let body_field = CanvasField {
            rect: Rect::from_min_max(
                pos2(geometry.text.left(), title_field.rect.bottom() + gap),
                geometry.text.max,
            ),
            font: slide_font(19.0 * scale),
            ink: ink.lerp_to_gamma(base, 0.14),
            align: geometry.align,
        };

        if editing {
            let title_hint = if beat {
                "Name this beat"
            } else {
                "Add a title"
            };
            let body_hint = if beat {
                "Describe the beat"
            } else {
                "Add slide text"
            };
            let (title, title_edit) = self.canvas_field(
                ui,
                slide.id,
                PitchDeckTextField::Title,
                title_hint,
                &title_field,
                (&slide.title, &slide.title_styles),
            );
            let (body, body_edit) = self.canvas_field(
                ui,
                slide.id,
                PitchDeckTextField::Body,
                body_hint,
                &body_field,
                (&slide.body, &slide.body_styles),
            );
            if title.gained_focus() || body.gained_focus() {
                self.actions.push(DeckAction::EndTyping);
            }
            for edit in [title_edit, body_edit].into_iter().flatten() {
                self.edit(edit);
            }
            let focused = title.has_focus() || body.has_focus();
            if !focused && (title.lost_focus() || body.lost_focus()) {
                self.actions.push(DeckAction::EndTyping);
            }
            focused
        } else {
            title_field.paint(ui, &slide.title, &slide.title_styles);
            body_field.paint(ui, &slide.body, &slide.body_styles);
            false
        }
    }

    pub(super) fn canvas_field(
        &mut self,
        ui: &mut egui::Ui,
        slide: Id,
        target: PitchDeckTextField,
        hint: &str,
        field: &CanvasField,
        (text, styles): (&str, &[PitchDeckTextRun]),
    ) -> (egui::Response, Option<PitchDeckEdit>) {
        let name = match target {
            PitchDeckTextField::Title => "Title".into(),
            PitchDeckTextField::Body => "Body".into(),
            PitchDeckTextField::Object(id) => format!("Object Text {id}"),
        };
        let runs = RefCell::new(styles.to_vec());
        let mut draft = CanvasText::new(text.to_owned(), &runs);
        let mut layouter = |ui: &egui::Ui, buffer: &dyn egui::TextBuffer, width: f32| {
            field.galley(ui, buffer.as_str(), &runs.borrow(), width)
        };
        let field_rect = field.rect;
        let outline = field_rect.expand(4.0);
        let mut child = deck_region(ui, (slide, target), field_rect);
        child.style_mut().spacing.scroll.floating = true;
        child.spacing_mut().interact_size.y = 0.0;
        child.visuals_mut().weak_text_color = Some(field.ink.lerp_to_gamma(Color32::GRAY, 0.32));
        let dark_surface = field.ink.intensity() > 0.5;
        let accent = crate::theme::accent_color(dark_surface);
        let selection_base = if dark_surface {
            Color32::BLACK
        } else {
            Color32::WHITE
        };
        child.visuals_mut().selection.bg_fill = selection_base.lerp_to_gamma(accent, 0.4);
        child.visuals_mut().text_cursor.stroke.color = accent;
        let response = egui::ScrollArea::vertical()
            .max_height(field_rect.height())
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut draft)
                        .id_salt("text")
                        .layouter(&mut layouter)
                        .font(field.font.clone())
                        .text_color(field.ink)
                        .hint_text(RichText::new(hint).font(field.font.clone()))
                        .align(Align2([field.align, egui::Align::Min]))
                        .frame(Frame::NONE)
                        .desired_rows(1)
                        .desired_width(field_rect.width())
                        .min_size(field_rect.size()),
                )
            })
            .inner;
        if response.gained_focus() && !matches!(target, PitchDeckTextField::Object(_)) {
            self.state.select_object(None);
        }
        if response.has_focus() && !self.state.restore_text_selection {
            self.state.text_selection = egui::TextEdit::load_state(ui.ctx(), response.id)
                .and_then(|state| state.cursor.char_range())
                .and_then(|range| {
                    let [start, end] = range.sorted_cursors();
                    (start.index <= end.index).then_some(TextSelection {
                        slide,
                        field: target,
                        widget: response.id,
                        range: start.index.0..end.index.0,
                    })
                });
        }
        ui.painter().rect_stroke(
            outline,
            4.0,
            Stroke::new(
                1.0,
                if response.has_focus() {
                    self.palette.accent
                } else if response.hovered() || draft.text.is_empty() {
                    field.ink.gamma_multiply(0.44)
                } else {
                    Color32::TRANSPARENT
                },
            ),
            egui::StrokeKind::Inside,
        );
        self.controls
            .insert(format!("Pitch Deck Slide {name} {slide}"), field_rect);
        let text = draft.text;
        let runs = runs.into_inner();
        let edit = (response.changed() || runs != styles).then_some(PitchDeckEdit::SetStyledText {
            slide,
            field: target,
            text,
            styles: runs,
        });
        (response, edit)
    }
}
