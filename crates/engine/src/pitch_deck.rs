use crate::{Error, Result};
use scrupulous_studio_doc::{
    Document, Id, PitchDeckBounds, PitchDeckImage, PitchDeckLayout, PitchDeckObject,
    PitchDeckObjectAppearance, PitchDeckObjectKind, PitchDeckOverlay, PitchDeckOverlayKind,
    PitchDeckSlide, PitchDeckTextField, PitchDeckTextRun, PitchDeckTheme,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "edit", rename_all = "snake_case", deny_unknown_fields)]
pub enum PitchDeckEdit {
    AddPanel {
        after: Option<Id>,
    },
    AddStructureBeat {
        after: Option<Id>,
    },
    SetText {
        slide: Id,
        title: String,
        body: String,
    },
    SetStyledText {
        slide: Id,
        field: PitchDeckTextField,
        text: String,
        styles: Vec<PitchDeckTextRun>,
    },
    SetNotes {
        slide: Id,
        notes: String,
    },
    SetLayout {
        slide: Id,
        layout: PitchDeckLayout,
    },
    SetTheme {
        theme: PitchDeckTheme,
    },
    SetPhoto {
        slide: Id,
        image: Option<PitchDeckImage>,
    },
    SetBackgroundImage {
        slide: Id,
        image: Option<PitchDeckImage>,
    },
    SetBackgroundColor {
        slide: Id,
        color: [u8; 3],
    },
    SetImageAdjustments {
        slide: Id,
        background: bool,
        scale: f32,
        offset: [f32; 2],
        opacity: f32,
    },
    AddOverlay {
        slide: Id,
        kind: PitchDeckOverlayKind,
    },
    SetOverlay {
        slide: Id,
        index: usize,
        overlay: PitchDeckOverlay,
    },
    RemoveOverlay {
        slide: Id,
        index: usize,
    },
    AddObject {
        slide: Id,
        kind: PitchDeckObjectKind,
    },
    DuplicateObject {
        slide: Id,
        object: Id,
    },
    DeleteObject {
        slide: Id,
        object: Id,
    },
    SetObjectBounds {
        slide: Id,
        object: Id,
        bounds: PitchDeckBounds,
    },
    SetObjectAppearance {
        slide: Id,
        object: Id,
        appearance: PitchDeckObjectAppearance,
    },
    ReorderObject {
        slide: Id,
        object: Id,
        front: bool,
    },
    Duplicate {
        slide: Id,
    },
    Delete {
        slide: Id,
    },
    Move {
        slide: Id,
        before: Option<Id>,
    },
}

fn missing() -> Error {
    Error::Invalid("Pitch deck slide is missing".into())
}

fn slide_index(slides: &[PitchDeckSlide], id: Id) -> Result<usize> {
    slides
        .iter()
        .position(|slide| slide.id == id)
        .ok_or_else(missing)
}

fn object_index(slide: &PitchDeckSlide, id: Id) -> Result<usize> {
    slide
        .objects
        .iter()
        .position(|object| object.id == id)
        .ok_or_else(|| Error::Invalid("Pitch deck slide object is missing".into()))
}

fn ensure_overlay_available(
    overlays: &[PitchDeckOverlay],
    kind: PitchDeckOverlayKind,
) -> Result<()> {
    if overlays.iter().any(|overlay| overlay.kind == kind) {
        return Err(Error::Invalid(format!(
            "{} is already applied to this slide",
            kind.name()
        )));
    }
    Ok(())
}

pub(crate) fn apply(document: &mut Document, edit: PitchDeckEdit) -> Result<()> {
    let deck = document.pitch_deck.as_mut().ok_or_else(missing)?;
    match edit {
        PitchDeckEdit::AddPanel { after } => {
            let mut slide = PitchDeckSlide::panel(deck.allocate_id()?);
            slide.background_color = deck.theme.background();
            let target = after.map_or(Ok(deck.slides.len()), |id| {
                slide_index(&deck.slides, id).map(|index| index + 1)
            })?;
            deck.slides.insert(target, slide);
        }
        PitchDeckEdit::AddStructureBeat { after } => {
            let mut slide = PitchDeckSlide::structure_beat(deck.allocate_id()?);
            slide.background_color = deck.theme.background();
            let target = after.map_or(Ok(deck.slides.len()), |id| {
                slide_index(&deck.slides, id).map(|index| index + 1)
            })?;
            deck.slides.insert(target, slide);
        }
        PitchDeckEdit::SetText { slide, title, body } => {
            let target = slide_index(&deck.slides, slide)?;
            deck.slides[target].set_text(PitchDeckTextField::Title, title)?;
            deck.slides[target].set_text(PitchDeckTextField::Body, body)?;
        }
        PitchDeckEdit::SetStyledText {
            slide,
            field,
            text,
            styles,
        } => {
            let target = slide_index(&deck.slides, slide)?;
            let (current_text, current_styles) = deck.slides[target]
                .styled_text_mut(field)
                .ok_or_else(|| Error::Invalid("Pitch deck slide object is missing".into()))?;
            *current_text = text;
            *current_styles = styles;
        }
        PitchDeckEdit::SetNotes { slide, notes } => {
            let target = slide_index(&deck.slides, slide)?;
            deck.slides[target].notes = notes;
        }
        PitchDeckEdit::SetLayout { slide, layout } => {
            let target = slide_index(&deck.slides, slide)?;
            deck.slides[target].layout = layout;
        }
        PitchDeckEdit::SetTheme { theme } => {
            deck.theme = theme;
            let background = theme.background();
            for slide in &mut deck.slides {
                slide.background_color = background;
            }
        }
        PitchDeckEdit::SetPhoto { slide, image } => {
            let target = slide_index(&deck.slides, slide)?;
            deck.slides[target].photo = image;
        }
        PitchDeckEdit::SetBackgroundImage { slide, image } => {
            let target = slide_index(&deck.slides, slide)?;
            deck.slides[target].background_image = image;
        }
        PitchDeckEdit::SetBackgroundColor { slide, color } => {
            let target = slide_index(&deck.slides, slide)?;
            deck.slides[target].background_color = color;
            deck.slides[target].background_image = None;
        }
        PitchDeckEdit::SetImageAdjustments {
            slide,
            background,
            scale,
            offset,
            opacity,
        } => {
            let target = slide_index(&deck.slides, slide)?;
            let image = if background {
                deck.slides[target].background_image.as_mut()
            } else {
                deck.slides[target].photo.as_mut()
            }
            .ok_or_else(|| Error::Invalid("Pitch deck image is missing".into()))?;
            image.scale = scale;
            image.offset = offset;
            image.opacity = opacity;
        }
        PitchDeckEdit::AddOverlay { slide, kind } => {
            let target = slide_index(&deck.slides, slide)?;
            let overlays = &mut deck.slides[target].overlays;
            ensure_overlay_available(overlays, kind)?;
            overlays.push(PitchDeckOverlay::new(kind));
        }
        PitchDeckEdit::SetOverlay {
            slide,
            index,
            overlay,
        } => {
            if !overlay.valid() {
                return Err(Error::Invalid("Invalid pitch deck slide effect".into()));
            }
            let target = slide_index(&deck.slides, slide)?;
            let overlays = &mut deck.slides[target].overlays;
            let current = overlays
                .get(index)
                .ok_or_else(|| Error::Invalid("Pitch deck slide effect is missing".into()))?;
            if current.kind != overlay.kind {
                ensure_overlay_available(overlays, overlay.kind)?;
            }
            overlays[index] = overlay;
        }
        PitchDeckEdit::RemoveOverlay { slide, index } => {
            let target = slide_index(&deck.slides, slide)?;
            if index >= deck.slides[target].overlays.len() {
                return Err(Error::Invalid("Pitch deck slide effect is missing".into()));
            }
            deck.slides[target].overlays.remove(index);
        }
        PitchDeckEdit::AddObject { slide, kind } => {
            let target = slide_index(&deck.slides, slide)?;
            let id = deck.allocate_id()?;
            let slide = &mut deck.slides[target];
            slide.objects.push(PitchDeckObject::new(
                id,
                kind,
                slide.background_color,
                slide.objects.len(),
            ));
        }
        PitchDeckEdit::DuplicateObject { slide, object } => {
            let target = slide_index(&deck.slides, slide)?;
            let index = object_index(&deck.slides[target], object)?;
            let id = deck.allocate_id()?;
            let slide = &mut deck.slides[target];
            let mut duplicate = slide.objects[index].clone();
            duplicate.id = id;
            duplicate.bounds = duplicate.bounds.moved(0.035, 0.035);
            slide.objects.insert(index + 1, duplicate);
        }
        PitchDeckEdit::DeleteObject { slide, object } => {
            let target = slide_index(&deck.slides, slide)?;
            let slide = &mut deck.slides[target];
            let index = object_index(slide, object)?;
            slide.objects.remove(index);
        }
        PitchDeckEdit::SetObjectBounds {
            slide,
            object,
            bounds,
        } => {
            let target = slide_index(&deck.slides, slide)?;
            let slide = &mut deck.slides[target];
            let index = object_index(slide, object)?;
            slide.objects[index].bounds = bounds;
        }
        PitchDeckEdit::SetObjectAppearance {
            slide,
            object,
            appearance,
        } => {
            let target = slide_index(&deck.slides, slide)?;
            let slide = &mut deck.slides[target];
            let index = object_index(slide, object)?;
            slide.objects[index].appearance = appearance;
        }
        PitchDeckEdit::ReorderObject {
            slide,
            object,
            front,
        } => {
            let target = slide_index(&deck.slides, slide)?;
            let slide = &mut deck.slides[target];
            let index = object_index(slide, object)?;
            let object = slide.objects.remove(index);
            if front {
                slide.objects.push(object);
            } else {
                slide.objects.insert(0, object);
            }
        }
        PitchDeckEdit::Duplicate { slide } => {
            let index = slide_index(&deck.slides, slide)?;
            let id = deck.allocate_id()?;
            let mut duplicate = deck.slides[index].clone();
            duplicate.id = id;
            deck.slides.insert(index + 1, duplicate);
        }
        PitchDeckEdit::Delete { slide } => {
            let index = slide_index(&deck.slides, slide)?;
            deck.slides.remove(index);
        }
        PitchDeckEdit::Move { slide, before } => {
            if before == Some(slide) {
                return Ok(());
            }
            let index = slide_index(&deck.slides, slide)?;
            let entry = deck.slides.remove(index);
            let target =
                before.map_or(Ok(deck.slides.len()), |id| slide_index(&deck.slides, id))?;
            deck.slides.insert(target, entry);
        }
    }
    Ok(())
}

impl PitchDeckEdit {
    pub(crate) fn slide(&self) -> Option<Id> {
        match self {
            Self::SetText { slide, .. }
            | Self::SetStyledText { slide, .. }
            | Self::SetNotes { slide, .. }
            | Self::SetLayout { slide, .. }
            | Self::SetPhoto { slide, .. }
            | Self::SetBackgroundImage { slide, .. }
            | Self::SetBackgroundColor { slide, .. }
            | Self::SetImageAdjustments { slide, .. }
            | Self::AddOverlay { slide, .. }
            | Self::SetOverlay { slide, .. }
            | Self::RemoveOverlay { slide, .. }
            | Self::AddObject { slide, .. }
            | Self::DuplicateObject { slide, .. }
            | Self::DeleteObject { slide, .. }
            | Self::SetObjectBounds { slide, .. }
            | Self::SetObjectAppearance { slide, .. }
            | Self::ReorderObject { slide, .. }
            | Self::Duplicate { slide }
            | Self::Delete { slide }
            | Self::Move { slide, .. } => Some(*slide),
            Self::AddPanel { .. } | Self::AddStructureBeat { .. } | Self::SetTheme { .. } => None,
        }
    }

    pub(crate) fn is_text_edit(&self) -> bool {
        matches!(
            self,
            Self::SetText { .. } | Self::SetStyledText { .. } | Self::SetNotes { .. }
        )
    }

    pub(crate) fn is_image_adjustment(&self) -> Option<bool> {
        match self {
            Self::SetImageAdjustments { background, .. } => Some(*background),
            _ => None,
        }
    }
}
