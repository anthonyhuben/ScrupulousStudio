//! Ordered presentation slides and structural beat dividers.
use crate::{Document, DocumentKind, Error, Id, TitlePage};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::HashSet;

mod objects;
mod text;
pub use objects::{
    PitchDeckBounds, PitchDeckObject, PitchDeckObjectAppearance, PitchDeckObjectKind,
    PitchDeckTextAlign,
};
pub use text::{PitchDeckTextField, PitchDeckTextRun};

const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
const MAX_SLIDES: usize = 2_000;
pub const MAX_PITCH_DECK_OVERLAYS: usize = PitchDeckOverlayKind::LIBRARY.len();

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PitchDeckSlideKind {
    #[default]
    Panel,
    StructureBeat,
}

/// Reusable composition for a panel slide.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PitchDeckLayout {
    #[default]
    Split,
    ImageLeft,
    FullBleed,
    TitleCard,
    TextOnly,
    CenteredText,
    Blank,
}

/// A coordinated starting palette for new slides and deck-wide restyling.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PitchDeckTheme {
    #[default]
    Midnight,
    Editorial,
    Ocean,
    Ember,
}

impl PitchDeckTheme {
    pub const fn background(self) -> [u8; 3] {
        match self {
            Self::Midnight => [24, 32, 48],
            Self::Editorial => [239, 236, 226],
            Self::Ocean => [20, 53, 69],
            Self::Ember => [79, 43, 37],
        }
    }
}

/// A visual treatment painted over a slide's imagery and beneath its content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PitchDeckOverlayKind {
    Grain,
    Gradient,
    Vignette,
    Halftone,
    LightLeak,
    Scanlines,
    Aurora,
    Spotlight,
    TextScrim,
    Matte,
}

impl PitchDeckOverlayKind {
    pub const LIBRARY: [Self; 10] = [
        Self::Aurora,
        Self::Gradient,
        Self::Spotlight,
        Self::LightLeak,
        Self::Vignette,
        Self::TextScrim,
        Self::Matte,
        Self::Grain,
        Self::Halftone,
        Self::Scanlines,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Grain => "Grain",
            Self::Gradient => "Gradient",
            Self::Vignette => "Vignette",
            Self::Halftone => "Halftone",
            Self::LightLeak => "Light Leak",
            Self::Scanlines => "Scanlines",
            Self::Aurora => "Aurora",
            Self::Spotlight => "Spotlight",
            Self::TextScrim => "Text Scrim",
            Self::Matte => "Matte",
        }
    }
}

/// One configurable overlay from the built-in effects library.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PitchDeckOverlay {
    pub kind: PitchDeckOverlayKind,
    /// Effect strength from 0.0 (off) to 1.0 (full strength).
    pub opacity: f32,
    /// Tint used by color-based overlays.
    pub color: [u8; 3],
    /// Effect-specific size, spacing, or falloff from 0.0 to 1.0.
    pub detail: f32,
}

impl PitchDeckOverlay {
    pub const fn new(kind: PitchDeckOverlayKind) -> Self {
        let (opacity, color) = match kind {
            PitchDeckOverlayKind::Grain => (0.08, [255, 255, 255]),
            PitchDeckOverlayKind::Gradient => (0.62, [86, 80, 215]),
            PitchDeckOverlayKind::Vignette => (0.52, [9, 11, 24]),
            PitchDeckOverlayKind::Halftone => (0.48, [20, 29, 46]),
            PitchDeckOverlayKind::LightLeak => (0.56, [255, 149, 105]),
            PitchDeckOverlayKind::Scanlines => (0.39, [13, 20, 32]),
            PitchDeckOverlayKind::Aurora => (0.72, [125, 88, 238]),
            PitchDeckOverlayKind::Spotlight => (0.44, [136, 220, 255]),
            PitchDeckOverlayKind::TextScrim => (0.78, [7, 13, 25]),
            PitchDeckOverlayKind::Matte => (0.34, [219, 190, 156]),
        };
        Self {
            kind,
            opacity,
            color,
            detail: 0.5,
        }
    }

    pub fn valid(self) -> bool {
        (0.0..=1.0).contains(&self.opacity) && (0.0..=1.0).contains(&self.detail)
    }
}

impl Default for PitchDeckOverlay {
    fn default() -> Self {
        Self::new(PitchDeckOverlayKind::Grain)
    }
}

/// Embedded PNG or JPEG with fill crop and opacity adjustments.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PitchDeckImage {
    pub data: Vec<u8>,
    /// Fill zoom, where 1.0 fits the image to cover its frame.
    pub scale: f32,
    /// Crop position from -1.0 (start) to 1.0 (end).
    pub offset: [f32; 2],
    pub opacity: f32,
}

impl Default for PitchDeckImage {
    fn default() -> Self {
        Self {
            data: Vec::new(),
            scale: 1.0,
            offset: [0.0, 0.0],
            opacity: 1.0,
        }
    }
}

impl PitchDeckImage {
    pub fn new(data: Vec<u8>) -> Self {
        Self {
            data,
            ..Self::default()
        }
    }

    pub fn valid_header(&self) -> bool {
        if self.data.len() < 24 || self.data.len() > MAX_IMAGE_BYTES {
            return false;
        }
        let dimensions = if self.data.starts_with(b"\x89PNG\r\n\x1a\n")
            && self.data.get(12..16) == Some(b"IHDR")
        {
            let dimension = |offset| {
                self.data
                    .get(offset..offset + 4)
                    .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
                    .map(u32::from_be_bytes)
            };
            dimension(16).zip(dimension(20))
        } else if self.data.starts_with(&[0xff, 0xd8]) {
            jpeg_dimensions(&self.data)
        } else {
            None
        };
        dimensions.is_some_and(|(width, height)| {
            (1..=4096).contains(&width)
                && (1..=4096).contains(&height)
                && u64::from(width) * u64::from(height) <= 16_777_216
        }) && self.scale.is_finite()
            && (1.0..=4.0).contains(&self.scale)
            && self
                .offset
                .iter()
                .all(|value| value.is_finite() && (-1.0..=1.0).contains(value))
            && self.opacity.is_finite()
            && (0.0..=1.0).contains(&self.opacity)
    }

    pub fn estimated_bytes(&self) -> usize {
        self.data.len() + 32
    }
}

fn jpeg_dimensions(data: &[u8]) -> Option<(u32, u32)> {
    let mut index = 2;
    while index + 4 <= data.len() {
        if data[index] != 0xff {
            index += 1;
            continue;
        }
        while data.get(index) == Some(&0xff) {
            index += 1;
        }
        let marker = *data.get(index)?;
        index += 1;
        if matches!(marker, 0xd8 | 0xd9 | 0x01 | 0xd0..=0xd7) {
            continue;
        }
        let length = u16::from_be_bytes([*data.get(index)?, *data.get(index + 1)?]) as usize;
        if length < 2 || index + length > data.len() {
            return None;
        }
        if matches!(marker, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf) {
            let height = u16::from_be_bytes([*data.get(index + 3)?, *data.get(index + 4)?]);
            let width = u16::from_be_bytes([*data.get(index + 5)?, *data.get(index + 6)?]);
            return Some((u32::from(width), u32::from(height)));
        }
        index += length;
    }
    None
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PitchDeckSlide {
    pub id: Id,
    pub kind: PitchDeckSlideKind,
    pub title: String,
    pub body: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub title_styles: Vec<PitchDeckTextRun>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub body_styles: Vec<PitchDeckTextRun>,
    /// Presenter-only notes, never painted onto the slide.
    pub notes: String,
    pub layout: PitchDeckLayout,
    pub photo: Option<PitchDeckImage>,
    pub background_color: [u8; 3],
    pub background_image: Option<PitchDeckImage>,
    /// Freeform objects, ordered from back to front.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<PitchDeckObject>,
    /// Effects are painted over imagery and beneath slide content.
    #[serde(
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "read_slide_overlays"
    )]
    pub overlays: Vec<PitchDeckOverlay>,
}

fn read_slide_overlays<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<PitchDeckOverlay>, D::Error> {
    let mut overlays = Vec::<PitchDeckOverlay>::deserialize(deserializer)?;
    // Older decks could stack copies. Keep the first layer and its original place.
    let mut seen = HashSet::new();
    overlays.retain(|overlay| seen.insert(overlay.kind));
    Ok(overlays)
}

impl PitchDeckSlide {
    pub fn panel(id: Id) -> Self {
        Self {
            id,
            kind: PitchDeckSlideKind::Panel,
            title: String::new(),
            body: String::new(),
            title_styles: Vec::new(),
            body_styles: Vec::new(),
            notes: String::new(),
            layout: PitchDeckLayout::Split,
            photo: None,
            background_color: [26, 36, 52],
            background_image: None,
            objects: Vec::new(),
            overlays: Vec::new(),
        }
    }

    pub fn structure_beat(id: Id) -> Self {
        Self {
            id,
            kind: PitchDeckSlideKind::StructureBeat,
            title: "New Structure Beat".into(),
            body: String::new(),
            title_styles: Vec::new(),
            body_styles: Vec::new(),
            notes: String::new(),
            layout: PitchDeckLayout::TitleCard,
            photo: None,
            background_color: [22, 28, 38],
            background_image: None,
            objects: Vec::new(),
            overlays: Vec::new(),
        }
    }

    pub fn styled_text(&self, field: PitchDeckTextField) -> Option<(&str, &[PitchDeckTextRun])> {
        match field {
            PitchDeckTextField::Title => Some((&self.title, &self.title_styles)),
            PitchDeckTextField::Body => Some((&self.body, &self.body_styles)),
            PitchDeckTextField::Object(id) => self
                .object(id)
                .map(|object| (object.text.as_str(), object.styles.as_slice())),
        }
    }

    pub fn styled_text_mut(
        &mut self,
        field: PitchDeckTextField,
    ) -> Option<(&mut String, &mut Vec<PitchDeckTextRun>)> {
        match field {
            PitchDeckTextField::Title => Some((&mut self.title, &mut self.title_styles)),
            PitchDeckTextField::Body => Some((&mut self.body, &mut self.body_styles)),
            PitchDeckTextField::Object(id) => self
                .objects
                .iter_mut()
                .find(|object| object.id == id)
                .map(|object| (&mut object.text, &mut object.styles)),
        }
    }

    pub fn object(&self, id: Id) -> Option<&PitchDeckObject> {
        self.objects.iter().find(|object| object.id == id)
    }

    pub fn set_text(&mut self, field: PitchDeckTextField, text: String) -> Result<(), Error> {
        let (old, styles) = self
            .styled_text_mut(field)
            .ok_or_else(|| Error("Pitch deck slide object is missing".into()))?;
        PitchDeckTextRun::update(styles, old, &text);
        *old = text;
        Ok(())
    }

    pub fn estimated_bytes(&self) -> usize {
        self.title.len()
            + self.body.len()
            + self.notes.len()
            + self
                .objects
                .iter()
                .map(PitchDeckObject::estimated_bytes)
                .sum::<usize>()
            + (self.title_styles.len() + self.body_styles.len()) * size_of::<PitchDeckTextRun>()
            + self.overlays.len() * size_of::<PitchDeckOverlay>()
            + 96
            + self
                .photo
                .as_ref()
                .map_or(0, PitchDeckImage::estimated_bytes)
            + self
                .background_image
                .as_ref()
                .map_or(0, PitchDeckImage::estimated_bytes)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PitchDeck {
    pub slides: Vec<PitchDeckSlide>,
    #[serde(default)]
    pub theme: PitchDeckTheme,
    /// Pitch deck slides use their own stable identifier namespace.
    pub next_id: Id,
}

impl Default for PitchDeck {
    fn default() -> Self {
        Self {
            slides: vec![PitchDeckSlide::panel(1)],
            theme: PitchDeckTheme::default(),
            next_id: 2,
        }
    }
}

impl PitchDeck {
    pub fn allocate_id(&mut self) -> Result<Id, Error> {
        let id = self.next_id;
        self.next_id = id
            .checked_add(1)
            .ok_or_else(|| Error("Pitch deck identifier limit reached".into()))?;
        Ok(id)
    }

    pub fn estimated_bytes(&self) -> usize {
        32 + self
            .slides
            .iter()
            .map(PitchDeckSlide::estimated_bytes)
            .sum::<usize>()
    }

    pub fn validate(&self) -> Result<(), Error> {
        if self.slides.len() > MAX_SLIDES || self.next_id == 0 {
            return Err(Error("Pitch decks can contain up to 2,000 slides".into()));
        }
        let mut ids = HashSet::with_capacity(self.slides.len());
        for slide in &self.slides {
            PitchDeckObject::validate_all(&slide.objects, self.next_id)?;
            let mut effects = HashSet::new();
            if slide.overlays.len() > MAX_PITCH_DECK_OVERLAYS
                || slide
                    .overlays
                    .iter()
                    .any(|overlay| !overlay.valid() || !effects.insert(overlay.kind))
            {
                return Err(Error("Invalid pitch deck slide effects".into()));
            }
            if slide.id == 0 || slide.id >= self.next_id || !ids.insert(slide.id) {
                return Err(Error(
                    "Invalid or duplicate pitch deck slide identifier".into(),
                ));
            }
            if slide.title.len() > 512 * 1024
                || slide.body.len() > 512 * 1024
                || slide.notes.len() > 512 * 1024
                || slide.title.contains('\0')
                || slide.body.contains('\0')
                || slide.notes.contains('\0')
            {
                return Err(Error("Pitch deck slide text exceeds the limit".into()));
            }
            if !PitchDeckTextRun::valid(&slide.title_styles, &slide.title)
                || !PitchDeckTextRun::valid(&slide.body_styles, &slide.body)
            {
                return Err(Error("Invalid pitch deck text formatting".into()));
            }
            if slide
                .photo
                .as_ref()
                .is_some_and(|image| !image.valid_header())
                || slide
                    .background_image
                    .as_ref()
                    .is_some_and(|image| !image.valid_header())
            {
                return Err(Error(
                    "Pitch deck images must be PNG or JPEG files up to 8 MiB and 16 megapixels"
                        .into(),
                ));
            }
        }
        Ok(())
    }
}

impl Document {
    pub fn new_pitch_deck() -> Self {
        Self {
            kind: DocumentKind::PitchDeck,
            pitch_deck: Some(PitchDeck::default()),
            title_page: TitlePage {
                title: "Untitled Pitch Deck".into(),
                ..TitlePage::default()
            },
            ..Self::default()
        }
    }
}
