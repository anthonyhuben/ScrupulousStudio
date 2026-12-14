//! Title-page fields and formatting shared by the editor and exporters.
use crate::{TextStyle, TitlePage};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TitleField {
    Title,
    Credit,
    Author,
    Source,
    Contact,
    DraftDate,
}
impl TitleField {
    pub const ALL: [Self; 6] = [
        Self::Title,
        Self::Credit,
        Self::Author,
        Self::Source,
        Self::Contact,
        Self::DraftDate,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Credit => "credit",
            Self::Author => "author",
            Self::Source => "source",
            Self::Contact => "contact",
            Self::DraftDate => "draft_date",
        }
    }
    pub fn placeholder(self) -> &'static str {
        match self {
            Self::Title => "SCRIPT TITLE",
            Self::Credit => "Written by",
            Self::Author => "Name of First Writer",
            Self::Source => "Based on, If Any",
            Self::Contact => "Address\nPhone Number",
            Self::DraftDate => "",
        }
    }
    /// First baseline as a fraction of the paper height.
    pub fn position(self) -> f32 {
        match self {
            Self::Title => 0.38,
            Self::Credit => 0.445,
            Self::Author => 0.495,
            Self::Source => 0.57,
            Self::Contact => 0.93,
            Self::DraftDate => 0.88,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TitleAlignment {
    Left,
    #[default]
    Center,
    Right,
    Justify,
}
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TitleFormat {
    pub style: TextStyle,
    pub strikethrough: bool,
    pub uppercase: bool,
    pub alignment: TitleAlignment,
}
impl TitleFormat {
    pub fn for_field(field: TitleField) -> Self {
        Self {
            style: TextStyle {
                underline: field == TitleField::Title,
                ..Default::default()
            },
            alignment: if matches!(field, TitleField::Contact | TitleField::DraftDate) {
                TitleAlignment::Left
            } else {
                TitleAlignment::Center
            },
            ..Default::default()
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TitleImageAlignment {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TitleImage {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub png: Vec<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub svg: Option<String>,
    pub alignment: TitleImageAlignment,
    pub scale_percent: u16,
}
impl Default for TitleImage {
    fn default() -> Self {
        Self {
            png: Vec::new(),
            svg: None,
            alignment: TitleImageAlignment::Center,
            scale_percent: 100,
        }
    }
}

impl TitleImage {
    const MAX_PNG_BYTES: usize = 1024 * 1024;
    const MAX_SVG_BYTES: usize = 8 * 1024 * 1024;

    pub fn from_png(png: Vec<u8>) -> Self {
        Self {
            png,
            ..Self::default()
        }
    }

    pub fn from_svg(svg: String) -> Self {
        Self {
            svg: Some(svg),
            ..Self::default()
        }
    }

    /// Position and size in points, preserving the image's aspect ratio.
    pub fn layout(&self, paper_size: (f32, f32), image_size: (f32, f32)) -> (f32, f32, f32, f32) {
        let (paper_width, paper_height) = paper_size;
        let (image_width, image_height) = image_size;
        let scale = (216.0 / image_width.max(1.0)).min(120.0 / image_height.max(1.0))
            * f32::from(self.scale_percent.clamp(25, 200))
            / 100.0;
        let width = image_width * scale;
        let height = image_height * scale;
        let x = match self.alignment {
            TitleImageAlignment::Left => 72.0,
            TitleImageAlignment::Center => (paper_width - width) * 0.5,
            TitleImageAlignment::Right => paper_width - 72.0 - width,
        };
        let y = paper_height * 0.2 - height * 0.5;
        (x, y, width, height)
    }

    pub fn storage_len(&self) -> usize {
        self.svg.as_ref().map_or(self.png.len(), String::len)
    }

    pub(crate) fn valid_header(&self) -> bool {
        if !(25..=200).contains(&self.scale_percent) {
            return false;
        }
        if let Some(svg) = &self.svg {
            if !self.png.is_empty() || svg.len() > Self::MAX_SVG_BYTES || svg.contains('\0') {
                return false;
            }
            let svg = svg.trim_start_matches('\u{feff}').trim_start();
            return svg.starts_with("<svg")
                || (svg.starts_with("<?xml")
                    && svg.find("<svg").is_some_and(|position| position < 1024));
        }

        if self.png.len() < 33
            || self.png.len() > Self::MAX_PNG_BYTES
            || !self.png.starts_with(b"\x89PNG\r\n\x1a\n")
            || self.png.get(12..16) != Some(b"IHDR")
        {
            return false;
        }
        let dimension = |offset| {
            self.png
                .get(offset..offset + 4)
                .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
                .map(u32::from_be_bytes)
        };
        [dimension(16), dimension(20)]
            .into_iter()
            .all(|value| value.is_some_and(|n| (1..=4096).contains(&n)))
    }
}
impl TitlePage {
    pub fn text(&self, field: TitleField) -> &str {
        match field {
            TitleField::Title => &self.title,
            TitleField::Credit => &self.credit,
            TitleField::Author => &self.author,
            TitleField::Source => &self.source,
            TitleField::Contact => &self.contact,
            TitleField::DraftDate => &self.draft_date,
        }
    }
    pub fn text_mut(&mut self, field: TitleField) -> &mut String {
        match field {
            TitleField::Title => &mut self.title,
            TitleField::Credit => &mut self.credit,
            TitleField::Author => &mut self.author,
            TitleField::Source => &mut self.source,
            TitleField::Contact => &mut self.contact,
            TitleField::DraftDate => &mut self.draft_date,
        }
    }
    pub fn format(&self, field: TitleField) -> TitleFormat {
        self.formats
            .get(&field)
            .cloned()
            .unwrap_or_else(|| TitleFormat::for_field(field))
    }
    pub fn set_format(&mut self, field: TitleField, format: TitleFormat) {
        if format == TitleFormat::for_field(field) {
            self.formats.remove(&field);
        } else {
            self.formats.insert(field, format);
        }
    }
}
