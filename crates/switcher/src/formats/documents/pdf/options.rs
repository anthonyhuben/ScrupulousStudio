use rand::RngExt;
use scrupulous_studio_doc::Paper;
use serde::{Deserialize, Serialize};
use std::fmt;

/// A PDF open password. Debug output is always redacted so export options can be inspected safely.
#[derive(Clone, PartialEq, Eq)]
pub struct PdfPassword(String);

impl PdfPassword {
    pub const MAX_LENGTH: usize = 32;

    pub fn new(password: impl Into<String>) -> Result<Self, &'static str> {
        let password = password.into();
        let length = password.chars().count();
        if !(1..=Self::MAX_LENGTH).contains(&length) {
            return Err("PDF password must be between 1 and 32 characters.");
        }
        Ok(Self(password))
    }

    /// Generate a 32-character password from a 64-character alphabet using the system RNG.
    pub fn generate_random() -> Self {
        const ALPHABET: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let mut random = [0_u8; Self::MAX_LENGTH];
        rand::rng().fill(&mut random);
        let password = random
            .iter()
            .map(|byte| ALPHABET[usize::from(byte & 0x3f)] as char)
            .collect();
        Self(password)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for PdfPassword {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("[REDACTED]")
    }
}

/// Orientation/angle of the watermark on the page.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum WatermarkOrientation {
    /// Diagonal from top-left toward bottom-right (-35°), the Final Draft standard.
    DiagonalDescending,
    /// Diagonal from bottom-left toward top-right (+35°).
    DiagonalAscending,
    /// Horizontal (0°), centered or positioned.
    Horizontal,
    /// Vertical (-90°).
    Vertical,
    /// Custom angle in degrees.
    Custom(f32),
}

impl Default for WatermarkOrientation {
    fn default() -> Self {
        Self::DiagonalDescending
    }
}

/// Positioning of the watermark on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WatermarkPosition {
    /// Placed in the geometric center of the page (standard).
    #[default]
    Center,
    /// Placed in the top portion of the page (header region).
    Top,
    /// Placed in the bottom portion of the page (footer region).
    Bottom,
    /// Placed at the lower-right corner, inside the page margins.
    LowerRight,
    /// Repeated three times down the page.
    Triple,
    /// Security grid / tiled: repeated across the entire page in a security matrix
    /// preventing cropping or partial leaks.
    Tiled,
}

/// Z-order layering of the watermark relative to screenplay text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WatermarkLayer {
    /// Render watermark behind screenplay text (recommended for readability).
    #[default]
    BehindText,
    /// Render watermark over screenplay text (security overlay stamp).
    InFrontOfText,
}

/// Which pages receive the watermark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WatermarkPages {
    /// All pages including title page and body pages.
    #[default]
    All,
    /// Only script body pages (title page is kept clean).
    ScriptOnly,
    /// Only the title page.
    TitlePageOnly,
    /// Only the very first page of the script (Page 1).
    FirstScriptPageOnly,
}

/// Detailed configuration for PDF watermarking.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WatermarkOptions {
    /// Watermark text (supports multi-line with `\n` and dynamic tokens like `{{Date}}`, `{{Title}}`, `{{Recipient}}`).
    pub text: String,
    /// Opacity from 0.0 to 1.0 (default: 0.12).
    pub opacity: f32,
    /// Orientation / rotation angle.
    pub orientation: WatermarkOrientation,
    /// Placement on the page (Center, Top, Bottom, Tiled).
    pub position: WatermarkPosition,
    /// Layering (BehindText or InFrontOfText).
    pub layer: WatermarkLayer,
    /// Page targeting (All, ScriptOnly, TitlePageOnly, FirstScriptPageOnly).
    pub pages: WatermarkPages,
    /// Custom font size (in points). If `None`, automatically calculated to fit the page.
    pub font_size: Option<f32>,
    /// Color of the watermark (default: gray `RGB(128, 128, 128)`).
    pub color: scrupulous_studio_doc::Color,
    /// Fill the watermark glyphs with randomized dots instead of a solid color.
    #[serde(default)]
    pub random_noise: bool,
    /// Font style (bold, italic). Default: bold.
    pub bold: bool,
    pub italic: bool,
    /// Recipient / distribution name for personalized copy token expansion (`{{Recipient}}`).
    pub recipient: Option<String>,
}

impl Default for WatermarkOptions {
    fn default() -> Self {
        Self {
            text: String::new(),
            opacity: 0.12,
            orientation: WatermarkOrientation::DiagonalDescending,
            position: WatermarkPosition::Center,
            layer: WatermarkLayer::BehindText,
            pages: WatermarkPages::All,
            font_size: None,
            color: scrupulous_studio_doc::Color(128, 128, 128),
            random_noise: false,
            bold: true,
            italic: false,
            recipient: None,
        }
    }
}

impl WatermarkOptions {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Default::default()
        }
    }

    pub fn with_opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity.clamp(0.01, 1.0);
        self
    }

    pub fn with_orientation(mut self, orientation: WatermarkOrientation) -> Self {
        self.orientation = orientation;
        self
    }

    pub fn with_position(mut self, position: WatermarkPosition) -> Self {
        self.position = position;
        self
    }

    pub fn with_layer(mut self, layer: WatermarkLayer) -> Self {
        self.layer = layer;
        self
    }

    pub fn with_pages(mut self, pages: WatermarkPages) -> Self {
        self.pages = pages;
        self
    }

    pub fn with_font_size(mut self, font_size: f32) -> Self {
        self.font_size = Some(font_size.max(4.0));
        self
    }

    pub fn with_color(mut self, color: scrupulous_studio_doc::Color) -> Self {
        self.color = color;
        self
    }

    pub fn with_random_noise(mut self, random_noise: bool) -> Self {
        self.random_noise = random_noise;
        self
    }

    pub fn with_bold(mut self, bold: bool) -> Self {
        self.bold = bold;
        self
    }

    pub fn with_italic(mut self, italic: bool) -> Self {
        self.italic = italic;
        self
    }

    pub fn with_recipient(mut self, recipient: impl Into<String>) -> Self {
        self.recipient = Some(recipient.into());
        self
    }
}

/// Options for configuring PDF screenplay export.
#[derive(Clone, Debug)]
pub struct PdfExportOptions {
    /// Optional password required to open the exported PDF.
    pub password: Option<PdfPassword>,
    /// Override whether the document's smart apostrophe convention is applied.
    pub apply_smart_apostrophes: Option<bool>,
    /// Whether to keep inline text styles such as bold and italic.
    pub preserve_inline_formatting: Option<bool>,
    /// Whether to include the title page. If `None`, defaults to `d.include_title_page`.
    pub include_title_page: Option<bool>,
    /// Whether to generate PDF outline bookmarks for all scene headings and section acts (Final Draft 12/13 feature).
    pub include_bookmarks: bool,
    /// Override the document's paper size for this PDF.
    pub paper: Option<Paper>,
    /// Override the source document's screenplay baseline pitch.
    pub line_pitch: Option<PdfLinePitch>,
    /// Whether to print assigned scene numbers.
    pub include_scene_numbers: Option<bool>,
    /// Whether to keep explicit page breaks in the document.
    pub preserve_page_breaks: Option<bool>,
    /// Append attached notes after the document body.
    pub include_notes: bool,
    /// Include notes marked resolved in the notes section.
    pub include_resolved_notes: bool,
    /// Keep scenes marked omitted in the exported document.
    pub include_omitted_scenes: bool,
    /// Whether Novel chapter and part headings start a new page.
    pub chapters_start_new_page: Option<bool>,
    /// Watermark text shorthand to display across pages.
    pub watermark: Option<String>,
    /// Watermark opacity (0.0 to 1.0, default: 0.12).
    pub watermark_opacity: f32,
    /// Advanced watermark configuration (orientation, position, layering, color, multi-line, tiled grid).
    pub watermark_options: Option<WatermarkOptions>,
    /// Export only revised pages. If `None`, defaults to `d.revision_settings.revised_pages_only`.
    pub revised_pages_only: Option<bool>,
    /// Export revised pages with colored backgrounds. If `None`, defaults to `d.revision_settings.pdf_page_colors`.
    pub colored_pages: Option<bool>,
    /// Custom creator string in PDF metadata (defaults to "Final Draft 13 (Scrupulous)").
    pub creator: Option<String>,
    /// Custom producer string in PDF metadata (defaults to "Scrupulous").
    pub producer: Option<String>,
}

impl Default for PdfExportOptions {
    fn default() -> Self {
        Self {
            password: None,
            apply_smart_apostrophes: None,
            preserve_inline_formatting: None,
            include_title_page: None,
            include_bookmarks: true,
            paper: None,
            line_pitch: None,
            include_scene_numbers: None,
            preserve_page_breaks: None,
            include_notes: false,
            include_resolved_notes: true,
            include_omitted_scenes: true,
            chapters_start_new_page: None,
            watermark: None,
            watermark_opacity: 0.12,
            watermark_options: None,
            revised_pages_only: None,
            colored_pages: None,
            creator: None,
            producer: None,
        }
    }
}

impl PdfExportOptions {
    pub fn with_password(mut self, password: impl Into<String>) -> Result<Self, &'static str> {
        self.password = Some(PdfPassword::new(password)?);
        Ok(self)
    }

    pub fn with_watermark(mut self, text: impl Into<String>) -> Self {
        self.watermark = Some(text.into());
        self
    }

    pub fn with_watermark_opacity(mut self, opacity: f32) -> Self {
        self.watermark_opacity = opacity.clamp(0.01, 1.0);
        self
    }

    pub fn with_watermark_options(mut self, options: WatermarkOptions) -> Self {
        self.watermark_options = Some(options);
        self
    }

    pub fn with_bookmarks(mut self, include_bookmarks: bool) -> Self {
        self.include_bookmarks = include_bookmarks;
        self
    }

    pub fn with_title_page(mut self, include_title_page: bool) -> Self {
        self.include_title_page = Some(include_title_page);
        self
    }

    pub fn with_revised_pages_only(mut self, revised_pages_only: bool) -> Self {
        self.revised_pages_only = Some(revised_pages_only);
        self
    }

    pub fn with_colored_pages(mut self, colored_pages: bool) -> Self {
        self.colored_pages = Some(colored_pages);
        self
    }

    pub fn with_creator(mut self, creator: impl Into<String>) -> Self {
        self.creator = Some(creator.into());
        self
    }

    pub fn with_producer(mut self, producer: impl Into<String>) -> Self {
        self.producer = Some(producer.into());
        self
    }
}

/// Baseline pitch used for screenplay text in a PDF.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfLinePitch {
    ElevenPoints,
    TwelvePoints,
    ThirteenPoints,
    FourteenPoints,
}

impl PdfLinePitch {
    pub const ALL: [Self; 4] = [
        Self::ElevenPoints,
        Self::TwelvePoints,
        Self::ThirteenPoints,
        Self::FourteenPoints,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::ElevenPoints => "11 pt (Very Tight)",
            Self::TwelvePoints => "12 pt (Final Draft Normal)",
            Self::ThirteenPoints => "13 pt",
            Self::FourteenPoints => "14 pt",
        }
    }

    pub(super) const fn scale(self) -> f32 {
        match self {
            Self::ElevenPoints => 11.0 / 12.0,
            Self::TwelvePoints => 1.0,
            Self::ThirteenPoints => 13.0 / 12.0,
            Self::FourteenPoints => 14.0 / 12.0,
        }
    }
}
