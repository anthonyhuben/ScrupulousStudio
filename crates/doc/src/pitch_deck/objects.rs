use super::PitchDeckTextRun;
use crate::{Error, Id};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const MAX_OBJECTS: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PitchDeckObjectKind {
    TextBox,
    Rectangle,
    Ellipse,
}

/// Position and size as fractions of the slide.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PitchDeckBounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl PitchDeckBounds {
    pub const MIN_SIZE: f32 = 0.04;

    pub fn moved(self, dx: f32, dy: f32) -> Self {
        Self {
            x: (self.x + dx).clamp(0.0, (1.0 - self.width).max(0.0)),
            y: (self.y + dy).clamp(0.0, (1.0 - self.height).max(0.0)),
            ..self
        }
    }

    pub fn resized(self, dw: f32, dh: f32) -> Self {
        Self {
            width: (self.width + dw).clamp(Self::MIN_SIZE, (1.0 - self.x).max(Self::MIN_SIZE)),
            height: (self.height + dh).clamp(Self::MIN_SIZE, (1.0 - self.y).max(Self::MIN_SIZE)),
            ..self
        }
    }

    fn valid(self) -> bool {
        (0.0..=1.0).contains(&self.x)
            && (0.0..=1.0).contains(&self.y)
            && (Self::MIN_SIZE..=1.0).contains(&self.width)
            && (Self::MIN_SIZE..=1.0).contains(&self.height)
            && self.x + self.width <= 1.0 + f32::EPSILON
            && self.y + self.height <= 1.0 + f32::EPSILON
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PitchDeckTextAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PitchDeckObjectAppearance {
    pub fill: Option<[u8; 3]>,
    pub text_color: [u8; 3],
    pub text_size: u16,
    pub align: PitchDeckTextAlign,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PitchDeckObject {
    pub id: Id,
    pub kind: PitchDeckObjectKind,
    pub bounds: PitchDeckBounds,
    pub appearance: PitchDeckObjectAppearance,
    #[serde(default)]
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub styles: Vec<PitchDeckTextRun>,
}

impl PitchDeckObject {
    pub fn new(id: Id, kind: PitchDeckObjectKind, background: [u8; 3], index: usize) -> Self {
        let text_box = kind == PitchDeckObjectKind::TextBox;
        let [r, g, b] = background.map(f32::from);
        let light = r * 0.2126 + g * 0.7152 + b * 0.0722 > 153.0;
        let column = (index % 2) as f32;
        let row = ((index / 2) % 3) as f32;
        let offset = ((index / 6) % 4) as f32 * 0.02;
        Self {
            id,
            kind,
            bounds: PitchDeckBounds {
                x: 0.10 + column * 0.42 + offset,
                y: 0.64 - row * 0.24 + offset,
                width: 0.34,
                height: 0.20,
            },
            appearance: PitchDeckObjectAppearance {
                fill: (!text_box).then_some([52, 98, 142]),
                text_color: if text_box && light {
                    [26, 32, 44]
                } else {
                    [255; 3]
                },
                text_size: 32,
                align: if text_box {
                    PitchDeckTextAlign::Left
                } else {
                    PitchDeckTextAlign::Center
                },
            },
            text: String::new(),
            styles: Vec::new(),
        }
    }

    pub(super) fn estimated_bytes(&self) -> usize {
        self.text.len() + self.styles.len() * size_of::<PitchDeckTextRun>() + 96
    }

    pub(super) fn validate_all(objects: &[Self], next_id: Id) -> Result<(), Error> {
        if objects.len() > MAX_OBJECTS {
            return Err(Error(
                "A pitch deck slide can contain up to 128 objects".into(),
            ));
        }
        let mut ids = HashSet::with_capacity(objects.len());
        for object in objects {
            if object.id == 0
                || object.id >= next_id
                || !ids.insert(object.id)
                || !object.bounds.valid()
                || !(12..=144).contains(&object.appearance.text_size)
                || object.text.len() > 512 * 1024
                || object.text.contains('\0')
                || !PitchDeckTextRun::valid(&object.styles, &object.text)
            {
                return Err(Error("Invalid pitch deck slide object".into()));
            }
        }
        Ok(())
    }
}
