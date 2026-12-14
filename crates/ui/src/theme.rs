use egui::Color32;
use serde::{Deserialize, Serialize};

// Shared interface colors. Modes use these tokens; document themes and artwork
// retain their own content colors below.
pub(crate) const ACCENT_LIGHT: Color32 = Color32::from_rgb(34, 113, 111);
pub(crate) const ACCENT_DARK: Color32 = Color32::from_rgb(64, 196, 190);
const DARK_PAPER: Color32 = Color32::from_rgb(58, 58, 60);

pub(crate) fn accent_color(dark: bool) -> Color32 {
    if dark { ACCENT_DARK } else { ACCENT_LIGHT }
}

pub(crate) fn secondary_accent(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(140, 214, 173)
    } else {
        Color32::from_rgb(64, 130, 85)
    }
}

pub(crate) fn selection_fill(background: Color32, accent: Color32) -> Color32 {
    background.lerp_to_gamma(accent, 0.2)
}

fn default_page_selection(mode: ThemeMode) -> Color32 {
    selection_fill(
        if mode.has_dark_page() {
            DARK_PAPER
        } else {
            Color32::WHITE
        },
        accent_color(mode.has_dark_page()),
    )
}

/// Shared accents for text selection, carets, focused inputs, menus and controls.
pub(crate) fn apply_control_accent(visuals: &mut egui::Visuals, palette: Palette) {
    visuals.selection.bg_fill = if palette.follows_page {
        palette.ui_fill(0.18)
    } else {
        selection_fill(palette.chrome, palette.accent)
    };
    visuals.selection.stroke = egui::Stroke::new(1.0, palette.ink);
    let cursor_ink = if palette.follows_page {
        palette.ink
    } else {
        palette.paper_ink
    };
    visuals.text_cursor.stroke = egui::Stroke::new(1.5, cursor_ink);
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, palette.accent);
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, palette.accent);
}

/// Editing workspaces use the accent caret on their app-colored surfaces.
pub(crate) fn apply_workspace_accent(visuals: &mut egui::Visuals, palette: Palette) {
    apply_control_accent(visuals, palette);
    visuals.text_cursor.stroke = egui::Stroke::new(1.5, palette.accent);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ThemeMode {
    Light,
    Dark,
    #[default]
    DarkWithLightPage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UiColorSource {
    #[default]
    Default,
    Page,
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiColor {
    pub source: UiColorSource,
    pub custom: [u8; 3],
}

impl Default for UiColor {
    fn default() -> Self {
        Self {
            source: UiColorSource::Default,
            custom: [72, 125, 235],
        }
    }
}

/// Color source for the icons in the main toolbar.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ToolbarIconColor {
    /// Follow the app appearance's foreground and disabled colors.
    #[default]
    App,
    /// Match the current document page ink, adjusting for toolbar contrast.
    Page,
    /// Adapt a manually selected RGB color for readable toolbar contrast.
    Custom([u8; 3]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DocumentTheme {
    #[default]
    Default,
    BrightWhite,
    Ivory,
    Sepia,
    Parchment,
    Sand,
    Rose,
    Lavender,
    Mint,
    Ice,
    Slate,
    Midnight,
    Ocean,
    Forest,
    Plum,
    Espresso,
    Terminal,
    Blueprint,
    Amber,
    Contrast,
    Sky,
    Lemon,
    Carbon,
    Violet,
    Mist,
    Coral,
    Newsprint,
    Latte,
    Solar,
    Peach,
    Aqua,
    Periwinkle,
    Sage,
    Orchid,
    Graphite,
    Ember,
    Candlelight,
    Dusk,
    Abyss,
    Moss,
    Wine,
    Synth,
    Pressroom,
    Porcelain,
    Linden,
    Saffron,
    Deepwater,
    VioletHour,
    Kiln,
    Silvergrain,
    Custom,
}

/// Color family used to organize the theme picker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeGroup {
    Match,
    Studio,
    Custom,
    Neutral,
    Warm,
    Cool,
    Nature,
    Bloom,
}

impl ThemeGroup {
    pub const ALL: [ThemeGroup; 8] = [
        ThemeGroup::Match,
        ThemeGroup::Studio,
        ThemeGroup::Custom,
        ThemeGroup::Neutral,
        ThemeGroup::Warm,
        ThemeGroup::Cool,
        ThemeGroup::Nature,
        ThemeGroup::Bloom,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemeGroup::Match => "Match app",
            ThemeGroup::Studio => "Studio palettes",
            ThemeGroup::Custom => "Custom",
            ThemeGroup::Neutral => "Neutral",
            ThemeGroup::Warm => "Warm",
            ThemeGroup::Cool => "Cool",
            ThemeGroup::Nature => "Nature",
            ThemeGroup::Bloom => "Bloom",
        }
    }
}

/// Paper, ink, canvas and text-selection colors of a document theme.
#[derive(Clone, Copy)]
struct ThemeColors {
    paper: [u8; 3],
    ink: [u8; 3],
    canvas: [u8; 3],
    selection: [u8; 3],
}

/// One row of the document theme table. Adding a theme means adding one enum variant and
/// one row here; the picker, filtering and contrast tests all follow the table.
#[derive(Clone, Copy)]
struct ThemeSpec {
    theme: DocumentTheme,
    label: &'static str,
    description: &'static str,
    group: ThemeGroup,
    dark_page: bool,
    colors: Option<ThemeColors>,
    details: ThemeDetails,
}

#[allow(clippy::too_many_arguments)]
const fn spec(
    theme: DocumentTheme,
    label: &'static str,
    description: &'static str,
    group: ThemeGroup,
    dark_page: bool,
    paper: [u8; 3],
    ink: [u8; 3],
    canvas: [u8; 3],
    selection: [u8; 3],
) -> ThemeSpec {
    ThemeSpec {
        theme,
        label,
        description,
        group,
        dark_page,
        colors: Some(ThemeColors {
            paper,
            ink,
            canvas,
            selection,
        }),
        details: ThemeDetails::AUTO,
    }
}

use DocumentTheme as T;
use ThemeGroup as G;

const SPEC_COUNT: usize = 51;

// Light-paper themes work with the Light and Dark with Light Page appearances; dark-paper
// themes work with the Dark appearance. Every ink/paper and ink/selection pair is checked
// to meet 4.5:1 by the unit tests.
#[rustfmt::skip]
const SPECS: [ThemeSpec; SPEC_COUNT] = [
    ThemeSpec {
        theme: T::Default,
        label: "Default",
        description: "Paper follows the app appearance",
        group: G::Match,
        dark_page: false,
        colors: None,
        details: ThemeDetails::AUTO,
    },
    ThemeSpec {
        theme: T::Custom,
        label: "Custom",
        description: "Your own paper, ink and selection colors",
        group: G::Custom,
        dark_page: false,
        colors: None,
        details: ThemeDetails::AUTO,
    },
    studio(T::Pressroom, "Pressroom", "Warm stock with a charcoal sidebar", false,
        ThemeColors { paper: [250, 244, 234], ink: [42, 38, 48], canvas: [182, 168, 157], selection: [222, 202, 223] },
        ThemeDetails { chrome: Some([242, 232, 219]), sidebar: Some([48, 46, 60]), sidebar_text: Some([235, 228, 241]),
            accent: Some([131, 60, 98]), secondary: Some([131, 211, 197]), scene: Some([82, 58, 128]),
            notes: Some([26, 110, 103]), caret: Some([179, 55, 76]), ..ThemeDetails::AUTO }),
    studio(T::Porcelain, "Porcelain", "Cool porcelain with cobalt and mulberry", false,
        ThemeColors { paper: [247, 250, 254], ink: [38, 49, 68], canvas: [187, 205, 225], selection: [197, 221, 248] },
        ThemeDetails { chrome: Some([230, 238, 249]), sidebar: Some([215, 228, 243]), sidebar_text: Some([40, 57, 80]),
            accent: Some([35, 84, 161]), secondary: Some([141, 53, 104]), scene: Some([31, 83, 158]),
            notes: Some([132, 54, 108]), caret: Some([169, 66, 56]), ..ThemeDetails::AUTO }),
    studio(T::Linden, "Linden", "Pale botanical greens with plum and spruce", false,
        ThemeColors { paper: [240, 246, 231], ink: [39, 55, 46], canvas: [173, 194, 174], selection: [196, 224, 188] },
        ThemeDetails { chrome: Some([222, 235, 217]), sidebar: Some([206, 224, 207]), sidebar_text: Some([32, 64, 53]),
            accent: Some([20, 100, 76]), secondary: Some([106, 47, 93]), scene: Some([26, 93, 70]),
            notes: Some([121, 55, 87]), caret: Some([35, 113, 85]), ..ThemeDetails::AUTO }),
    studio(T::Saffron, "Saffron", "Soft ochre paper with brick and ocean blue", false,
        ThemeColors { paper: [248, 237, 211], ink: [57, 42, 31], canvas: [181, 155, 119], selection: [235, 206, 157] },
        ThemeDetails { chrome: Some([238, 220, 188]), sidebar: Some([227, 206, 174]), sidebar_text: Some([72, 50, 35]),
            accent: Some([131, 66, 38]), secondary: Some([36, 76, 111]), scene: Some([33, 76, 116]),
            notes: Some([124, 59, 46]), caret: Some([155, 63, 44]), ..ThemeDetails::AUTO }),
    studio(T::Deepwater, "Deepwater", "Blue spruce with sea glass and copper", true,
        ThemeColors { paper: [24, 56, 67], ink: [214, 239, 236], canvas: [10, 23, 31], selection: [38, 81, 92] },
        ThemeDetails { chrome: Some([17, 42, 54]), sidebar: Some([13, 34, 43]), sidebar_text: Some([171, 212, 217]),
            accent: Some([138, 225, 210]), secondary: Some([242, 181, 127]), scene: Some([131, 216, 238]),
            notes: Some([249, 177, 143]), caret: Some([239, 199, 119]), ..ThemeDetails::AUTO }),
    studio(T::VioletHour, "Violet Hour", "Blue-black paper with lilac and rose", true,
        ThemeColors { paper: [41, 35, 64], ink: [235, 228, 248], canvas: [19, 15, 32], selection: [72, 57, 107] },
        ThemeDetails { chrome: Some([31, 25, 51]), sidebar: Some([25, 20, 42]), sidebar_text: Some([198, 184, 224]),
            accent: Some([185, 169, 252]), secondary: Some([248, 171, 200]), scene: Some([210, 184, 251]),
            notes: Some([247, 167, 203]), caret: Some([164, 232, 193]), ..ThemeDetails::AUTO }),
    studio(T::Kiln, "Kiln", "Smoky clay with apricot and turquoise", true,
        ThemeColors { paper: [57, 37, 40], ink: [246, 227, 214], canvas: [26, 16, 21], selection: [90, 58, 62] },
        ThemeDetails { chrome: Some([44, 27, 32]), sidebar: Some([33, 22, 28]), sidebar_text: Some([231, 196, 190]),
            accent: Some([248, 177, 144]), secondary: Some([145, 223, 203]), scene: Some([251, 188, 157]),
            notes: Some([154, 221, 210]), caret: Some([250, 201, 127]), ..ThemeDetails::AUTO }),
    studio(T::Silvergrain, "Silvergrain", "Soft charcoal with brass and ice blue", true,
        ThemeColors { paper: [42, 45, 50], ink: [229, 231, 223], canvas: [20, 22, 25], selection: [65, 72, 82] },
        ThemeDetails { chrome: Some([34, 37, 42]), sidebar: Some([27, 30, 35]), sidebar_text: Some([191, 202, 215]),
            accent: Some([221, 199, 138]), secondary: Some([156, 206, 237]), scene: Some([165, 213, 239]),
            notes: Some([233, 202, 139]), caret: Some([241, 163, 151]), ..ThemeDetails::AUTO }),
    // Light paper · Neutral
    spec(T::BrightWhite, "Bright White", "Crisp white paper · blue-black ink", G::Neutral, false,
        [255, 255, 255], [23, 36, 52], [213, 223, 232], [202, 226, 250]),
    spec(T::Newsprint, "Newsprint", "Gray newsprint paper · soft black ink", G::Neutral, false,
        [237, 237, 233], [30, 30, 33], [201, 201, 196], [214, 214, 206]),
    spec(T::Mist, "Mist", "Blue-white paper · slate ink", G::Neutral, false,
        [243, 249, 252], [40, 57, 68], [195, 215, 222], [213, 230, 247]),
    spec(T::Sand, "Sand", "Muted beige paper · warm gray ink", G::Neutral, false,
        [229, 222, 208], [57, 53, 47], [187, 181, 166], [219, 205, 182]),
    // Light paper · Warm
    spec(T::Ivory, "Ivory", "Soft cream paper · charcoal ink", G::Warm, false,
        [250, 246, 232], [51, 47, 39], [214, 210, 192], [244, 228, 189]),
    spec(T::Latte, "Latte", "Milky coffee paper · espresso ink", G::Warm, false,
        [244, 234, 222], [58, 42, 34], [208, 191, 174], [232, 214, 192]),
    spec(T::Sepia, "Sepia", "Warm tan paper · brown ink", G::Warm, false,
        [242, 225, 194], [76, 49, 29], [196, 172, 139], [233, 204, 159]),
    spec(T::Parchment, "Parchment", "Golden paper · antique ink", G::Warm, false,
        [239, 218, 166], [67, 49, 26], [188, 164, 114], [232, 203, 136]),
    spec(T::Solar, "Solar", "Pale cream paper · deep teal ink", G::Warm, false,
        [253, 246, 227], [7, 54, 66], [225, 218, 196], [238, 229, 196]),
    spec(T::Lemon, "Lemon", "Soft yellow paper · walnut ink", G::Warm, false,
        [255, 248, 221], [66, 52, 28], [220, 203, 150], [246, 229, 160]),
    spec(T::Peach, "Peach", "Apricot paper · cocoa ink", G::Warm, false,
        [255, 237, 224], [84, 43, 26], [226, 196, 176], [250, 214, 190]),
    spec(T::Coral, "Coral", "Soft coral paper · warm brown ink", G::Warm, false,
        [255, 239, 234], [76, 47, 42], [220, 193, 183], [247, 216, 208]),
    // Light paper · Cool
    spec(T::Ice, "Ice", "Cool blue paper · navy ink", G::Cool, false,
        [232, 243, 252], [29, 52, 76], [181, 206, 226], [191, 224, 247]),
    spec(T::Sky, "Sky", "Pale blue paper · deep blue ink", G::Cool, false,
        [239, 247, 255], [35, 53, 73], [196, 216, 237], [204, 228, 249]),
    spec(T::Aqua, "Aqua", "Pale aqua paper · deep teal ink", G::Cool, false,
        [228, 247, 246], [16, 66, 72], [170, 208, 208], [188, 230, 228]),
    spec(T::Periwinkle, "Periwinkle", "Soft indigo paper · midnight ink", G::Cool, false,
        [234, 236, 255], [36, 40, 104], [186, 190, 230], [207, 212, 250]),
    // Light paper · Nature
    spec(T::Mint, "Mint", "Pale green paper · forest ink", G::Nature, false,
        [232, 245, 234], [30, 64, 43], [182, 207, 188], [196, 231, 206]),
    spec(T::Sage, "Sage", "Gray-green paper · pine ink", G::Nature, false,
        [233, 239, 226], [40, 58, 36], [186, 198, 172], [206, 223, 188]),
    // Light paper · Bloom
    spec(T::Rose, "Rose", "Blush paper · burgundy ink", G::Bloom, false,
        [252, 233, 237], [78, 37, 52], [217, 183, 194], [249, 203, 214]),
    spec(T::Lavender, "Lavender", "Lilac paper · violet ink", G::Bloom, false,
        [240, 234, 252], [55, 39, 83], [201, 189, 218], [219, 205, 246]),
    spec(T::Orchid, "Orchid", "Pink-lilac paper · plum ink", G::Bloom, false,
        [250, 234, 250], [78, 30, 84], [214, 184, 216], [240, 206, 242]),
    // Dark paper · Neutral
    spec(T::Slate, "Slate", "Slate paper · soft white ink", G::Neutral, true,
        [48, 55, 66], [233, 238, 245], [28, 33, 42], [72, 88, 110]),
    spec(T::Carbon, "Carbon", "Charcoal paper · silver ink", G::Neutral, true,
        [36, 41, 49], [232, 237, 243], [18, 22, 29], [58, 66, 78]),
    spec(T::Graphite, "Graphite", "Neutral gray paper · bright ink", G::Neutral, true,
        [36, 36, 38], [232, 232, 234], [18, 18, 19], [64, 64, 68]),
    spec(T::Contrast, "High Contrast", "Pure black paper · white ink", G::Neutral, true,
        [0, 0, 0], [255, 255, 255], [22, 22, 22], [65, 65, 65]),
    // Dark paper · Warm
    spec(T::Espresso, "Espresso", "Coffee paper · cream ink", G::Warm, true,
        [49, 37, 31], [244, 225, 198], [29, 22, 18], [82, 58, 46]),
    spec(T::Amber, "Amber", "Near-black paper · amber ink", G::Warm, true,
        [30, 26, 19], [250, 199, 105], [10, 8, 5], [70, 52, 28]),
    spec(T::Ember, "Ember", "Burnt umber paper · peach ink", G::Warm, true,
        [50, 29, 23], [255, 214, 184], [22, 11, 8], [88, 46, 34]),
    spec(T::Candlelight, "Candlelight", "Dim sepia paper · parchment ink", G::Warm, true,
        [40, 34, 25], [236, 220, 190], [22, 18, 13], [76, 64, 42]),
    // Dark paper · Cool
    spec(T::Midnight, "Midnight", "Deep navy paper · moonlight ink", G::Cool, true,
        [23, 35, 60], [215, 229, 252], [9, 15, 28], [34, 54, 96]),
    spec(T::Ocean, "Ocean", "Deep teal paper · seafoam ink", G::Cool, true,
        [17, 48, 58], [203, 240, 236], [9, 29, 37], [24, 76, 92]),
    spec(T::Abyss, "Abyss", "Trench teal paper · aqua ink", G::Cool, true,
        [11, 36, 43], [186, 244, 240], [3, 12, 15], [14, 60, 70]),
    spec(T::Blueprint, "Blueprint", "Cobalt paper · icy white ink", G::Cool, true,
        [22, 57, 114], [229, 244, 255], [12, 35, 77], [36, 88, 160]),
    spec(T::Dusk, "Dusk", "Indigo paper · periwinkle ink", G::Cool, true,
        [30, 32, 58], [224, 226, 255], [16, 17, 34], [54, 58, 104]),
    // Dark paper · Nature
    spec(T::Forest, "Forest", "Dark green paper · sage ink", G::Nature, true,
        [27, 47, 35], [217, 236, 202], [14, 29, 20], [38, 72, 50]),
    spec(T::Moss, "Moss", "Olive paper · lichen ink", G::Nature, true,
        [38, 43, 29], [226, 232, 196], [21, 25, 15], [66, 76, 44]),
    spec(T::Terminal, "Terminal", "Black-green paper · green ink", G::Nature, true,
        [13, 30, 18], [139, 235, 153], [3, 9, 5], [20, 58, 30]),
    // Dark paper · Bloom
    spec(T::Plum, "Plum", "Aubergine paper · lilac ink", G::Bloom, true,
        [48, 30, 52], [243, 220, 247], [30, 17, 34], [82, 48, 90]),
    spec(T::Violet, "Violet", "Deep violet paper · lavender ink", G::Bloom, true,
        [46, 34, 56], [239, 225, 247], [27, 19, 35], [75, 53, 87]),
    spec(T::Wine, "Wine", "Claret paper · blush ink", G::Bloom, true,
        [56, 22, 36], [250, 218, 228], [31, 11, 19], [104, 40, 62]),
    spec(T::Synth, "Synth", "Ultraviolet paper · neon pink ink", G::Bloom, true,
        [38, 22, 58], [255, 184, 236], [14, 7, 24], [74, 38, 110]),
];

const fn studio(
    theme: DocumentTheme,
    label: &'static str,
    description: &'static str,
    dark_page: bool,
    colors: ThemeColors,
    details: ThemeDetails,
) -> ThemeSpec {
    ThemeSpec {
        theme,
        label,
        description,
        group: G::Studio,
        dark_page,
        colors: Some(colors),
        details,
    }
}

impl DocumentTheme {
    pub const ALL: [Self; SPEC_COUNT] = {
        let mut all = [Self::Default; SPEC_COUNT];
        let mut index = 0;
        while index < SPEC_COUNT {
            all[index] = SPECS[index].theme;
            index += 1;
        }
        all
    };

    fn spec(self) -> &'static ThemeSpec {
        SPECS
            .iter()
            .find(|spec| spec.theme == self)
            .unwrap_or(&SPECS[0])
    }

    pub fn label(self) -> &'static str {
        self.spec().label
    }

    pub fn description(self) -> &'static str {
        self.spec().description
    }

    pub fn group(self) -> ThemeGroup {
        self.spec().group
    }

    pub fn details(self) -> ThemeDetails {
        self.spec().details
    }

    pub fn matches_appearance(self, mode: ThemeMode) -> bool {
        matches!(self, Self::Default | Self::Custom)
            || self.spec().dark_page == mode.has_dark_page()
    }

    fn colors(self) -> Option<ThemeColors> {
        self.spec().colors
    }

    pub fn selection_color(self, mode: ThemeMode) -> Color32 {
        match self.colors() {
            Some(c) => Color32::from_rgb(c.selection[0], c.selection[1], c.selection[2]),
            None => default_page_selection(mode),
        }
    }
}

fn rgb([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

fn linear_luminance(color: Color32) -> f32 {
    let linear = |channel: u8| {
        let value = f32::from(channel) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
}

/// WCAG contrast ratio between two colors, from 1 (identical) to 21 (black on white).
pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    let (a, b) = (linear_luminance(a), linear_luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub(crate) fn contrasting_color(color: Color32, background: Color32, min_ratio: f32) -> Color32 {
    if contrast_ratio(color, background) >= min_ratio {
        return color;
    }
    let target = if contrast_ratio(Color32::BLACK, background)
        >= contrast_ratio(Color32::WHITE, background)
    {
        Color32::BLACK
    } else {
        Color32::WHITE
    };
    blend_for_contrast(color, target, background, min_ratio)
}

fn blend_for_contrast(
    color: Color32,
    target: Color32,
    background: Color32,
    min_ratio: f32,
) -> Color32 {
    if contrast_ratio(color, background) >= min_ratio {
        return color;
    }
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..10 {
        let amount = (low + high) * 0.5;
        if contrast_ratio(color.lerp_to_gamma(target, amount), background) >= min_ratio {
            high = amount;
        } else {
            low = amount;
        }
    }
    color.lerp_to_gamma(target, high)
}

/// User-chosen paper, ink and selection colors for [`DocumentTheme::Custom`]. The canvas
/// behind the page is derived from the paper so it always stays distinct.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomTheme {
    pub paper: [u8; 3],
    pub ink: [u8; 3],
    pub selection: [u8; 3],
}

impl Default for CustomTheme {
    fn default() -> Self {
        Self {
            paper: [250, 248, 244],
            ink: [34, 34, 40],
            selection: [206, 222, 242],
        }
    }
}

impl CustomTheme {
    /// Minimum ink contrast against paper and selection, matching the built-in themes.
    pub const MIN_CONTRAST: f32 = 4.5;

    /// Starts from the colors of an existing theme in the given appearance.
    pub fn from_document(mode: ThemeMode, document: DocumentTheme) -> Self {
        let palette = Palette::for_document(mode, document);
        let bytes = |c: Color32| [c.r(), c.g(), c.b()];
        Self {
            paper: bytes(palette.paper),
            ink: bytes(palette.paper_ink),
            selection: bytes(palette.selection),
        }
    }

    /// Backdrop around the page: darker than light paper, deeper than dark paper.
    pub fn canvas(self) -> [u8; 3] {
        let factor = if rgb(self.paper).intensity() > 0.5 {
            0.84
        } else {
            0.45
        };
        self.paper
            .map(|channel| (f32::from(channel) * factor).round() as u8)
    }

    pub fn ink_contrast(self) -> f32 {
        contrast_ratio(rgb(self.ink), rgb(self.paper))
    }

    pub fn selection_contrast(self) -> f32 {
        contrast_ratio(rgb(self.ink), rgb(self.selection))
    }

    pub fn is_readable(self) -> bool {
        self.ink_contrast() >= Self::MIN_CONTRAST && self.selection_contrast() >= Self::MIN_CONTRAST
    }

    /// Black or white ink, whichever reads better on the paper.
    pub fn with_best_ink(mut self) -> Self {
        let dark = [20, 20, 24];
        let light = [242, 242, 246];
        self.ink = if contrast_ratio(rgb(dark), rgb(self.paper))
            >= contrast_ratio(rgb(light), rgb(self.paper))
        {
            dark
        } else {
            light
        };
        self
    }

    /// A selection tint blended from the paper toward the ink, kept readable under the ink.
    pub fn with_auto_selection(mut self) -> Self {
        let mut amount = 0.22_f32;
        loop {
            let blend = |p: u8, i: u8| {
                (f32::from(p) + (f32::from(i) - f32::from(p)) * amount).round() as u8
            };
            self.selection = [
                blend(self.paper[0], self.ink[0]),
                blend(self.paper[1], self.ink[1]),
                blend(self.paper[2], self.ink[2]),
            ];
            if amount <= 0.04 || self.selection_contrast() >= Self::MIN_CONTRAST {
                return self;
            }
            amount -= 0.03;
        }
    }
}

/// Optional colors layered over the paper palette. Missing roles inherit the theme defaults.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeDetails {
    pub chrome: Option<[u8; 3]>,
    pub sidebar: Option<[u8; 3]>,
    pub sidebar_text: Option<[u8; 3]>,
    pub accent: Option<[u8; 3]>,
    pub secondary: Option<[u8; 3]>,
    pub scene: Option<[u8; 3]>,
    pub notes: Option<[u8; 3]>,
    pub muted: Option<[u8; 3]>,
    pub caret: Option<[u8; 3]>,
}

impl ThemeDetails {
    const AUTO: Self = Self {
        chrome: None,
        sidebar: None,
        sidebar_text: None,
        accent: None,
        secondary: None,
        scene: None,
        notes: None,
        muted: None,
        caret: None,
    };

    pub(crate) fn is_automatic(&self) -> bool {
        *self == Self::AUTO
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub mode: ThemeMode,
    pub document: DocumentTheme,
    pub custom: CustomTheme,
    pub ui_color: UiColor,
    #[serde(skip_serializing_if = "ThemeDetails::is_automatic")]
    pub custom_details: ThemeDetails,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 3] = [
        ThemeMode::Light,
        ThemeMode::Dark,
        ThemeMode::DarkWithLightPage,
    ];

    pub fn is_dark(self) -> bool {
        matches!(self, ThemeMode::Dark | ThemeMode::DarkWithLightPage)
    }

    pub fn has_dark_page(self) -> bool {
        self == ThemeMode::Dark
    }

    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::Light => "Light",
            ThemeMode::Dark => "Dark",
            ThemeMode::DarkWithLightPage => "Dark with Light Page",
        }
    }

    pub fn next(self) -> Self {
        match self {
            ThemeMode::Light => ThemeMode::Dark,
            ThemeMode::Dark => ThemeMode::DarkWithLightPage,
            ThemeMode::DarkWithLightPage => ThemeMode::Light,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Palette {
    pub follows_page: bool,
    pub details: ThemeDetails,
    pub chrome: Color32,
    pub canvas: Color32,
    pub paper: Color32,
    pub ink: Color32,
    pub paper_ink: Color32,
    pub muted: Color32,
    pub paper_muted: Color32,
    pub line: Color32,
    pub lane: Color32,
    pub outline: Color32,
    pub accent: Color32,
    pub selection: Color32,
}

impl Palette {
    pub fn for_document(mode: ThemeMode, document: DocumentTheme) -> Self {
        Self::for_appearance(mode, document, &CustomTheme::default())
    }

    pub fn for_appearance(mode: ThemeMode, document: DocumentTheme, custom: &CustomTheme) -> Self {
        let mut palette = Self::new(mode);
        if document == DocumentTheme::Custom {
            palette.paper = rgb(custom.paper);
            palette.paper_ink = rgb(custom.ink);
            palette.canvas = rgb(custom.canvas());
            palette.paper_muted = palette.paper.lerp_to_gamma(palette.paper_ink, 0.65);
            palette.selection = rgb(custom.selection);
        } else if document.matches_appearance(mode)
            && let Some(colors) = document.colors()
        {
            let [r, g, b] = colors.paper;
            palette.paper = Color32::from_rgb(r, g, b);
            let [r, g, b] = colors.ink;
            palette.paper_ink = Color32::from_rgb(r, g, b);
            let [r, g, b] = colors.canvas;
            palette.canvas = Color32::from_rgb(r, g, b);
            palette.paper_muted = palette.paper.lerp_to_gamma(palette.paper_ink, 0.65);
            palette.selection = document.selection_color(mode);
            palette.details = document.details();
        }
        palette
    }

    pub fn with_ui_color(mut self, settings: UiColor) -> Self {
        match settings.source {
            UiColorSource::Default => {}
            UiColorSource::Page => {
                self.follows_page = true;
                self.chrome = self.details.chrome.map_or(self.paper, rgb);
                self.ink =
                    contrasting_color(self.paper_ink, self.chrome, CustomTheme::MIN_CONTRAST);
                self.lane = self.ui_fill(0.08);
                self.line = self.chrome.lerp_to_gamma(self.ink, 0.24);
                self.muted = blend_for_contrast(
                    self.chrome.lerp_to_gamma(self.ink, 0.65),
                    self.ink,
                    self.ui_fill(0.18),
                    CustomTheme::MIN_CONTRAST,
                );
                self.accent = contrasting_color(
                    self.details.accent.map_or(self.ink, rgb),
                    self.ui_fill(0.18),
                    CustomTheme::MIN_CONTRAST,
                );
                self.outline = self.accent;
                if let Some(muted) = self.details.muted {
                    self.muted = contrasting_color(
                        rgb(muted),
                        self.ui_fill(0.18),
                        CustomTheme::MIN_CONTRAST,
                    );
                }
            }
            UiColorSource::Custom => {
                let color = rgb(settings.custom);
                self.chrome = self.chrome.lerp_to_gamma(color, 0.16);
                self.lane = self.lane.lerp_to_gamma(color, 0.16);
                self.line = self.line.lerp_to_gamma(color, 0.16);
                self.accent = contrasting_color(color, self.chrome, 4.5);
                self.outline = self.accent;
            }
        }
        self
    }

    pub fn sidebar(mut self) -> Self {
        if !self.follows_page || self.details.is_automatic() {
            return self;
        }
        self.chrome = self.details.sidebar.map_or(self.lane, rgb);
        self.ink = contrasting_color(
            self.details.sidebar_text.map_or(self.ink, rgb),
            self.chrome,
            4.5,
        );
        self.lane = self.ui_fill(0.08);
        self.line = self.chrome.lerp_to_gamma(self.ink, 0.24);
        self.muted = blend_for_contrast(
            self.details
                .muted
                .map_or_else(|| self.chrome.lerp_to_gamma(self.ink, 0.65), rgb),
            self.ink,
            self.ui_fill(0.18),
            4.5,
        );
        self.accent = contrasting_color(
            self.details.secondary.map_or(self.accent, rgb),
            self.ui_fill(0.18),
            4.5,
        );
        self.outline = self.accent;
        self
    }

    pub fn paper_detail(self, color: Option<[u8; 3]>, fallback: Color32) -> Color32 {
        color.map_or(fallback, |color| {
            contrasting_color(rgb(color), self.paper, 4.5)
        })
    }

    pub fn heading_ink(self) -> Color32 {
        self.accented_text_ink(self.details.scene)
    }

    pub fn notes_ink(self) -> Color32 {
        self.accented_text_ink(self.details.notes)
    }

    fn accented_text_ink(self, color: Option<[u8; 3]>) -> Color32 {
        let Some(color) = color else {
            return self.paper_ink;
        };
        let min = CustomTheme::MIN_CONTRAST;
        let ink = contrasting_color(rgb(color), self.paper, min);
        if contrast_ratio(ink, self.selection) >= min
            || contrast_ratio(self.paper_ink, self.selection) < min
        {
            return ink;
        }
        let adjusted = blend_for_contrast(ink, self.paper_ink, self.selection, min);
        if contrast_ratio(adjusted, self.paper) >= min {
            adjusted
        } else {
            self.paper_ink
        }
    }

    pub fn caret_ink(self) -> Color32 {
        self.paper_detail(self.details.caret, self.paper_ink)
    }

    pub fn on_accent(self, accent: Color32) -> Color32 {
        if self.follows_page {
            contrasting_color(self.chrome, accent, 4.5)
        } else {
            self.paper
        }
    }

    pub fn apply_sidebar(self, visuals: &mut egui::Visuals) {
        if !self.follows_page || self.details.is_automatic() {
            return;
        }
        visuals.dark_mode = self.has_dark_chrome();
        visuals.panel_fill = self.chrome;
        visuals.window_fill = self.chrome;
        visuals.window_stroke.color = self.line;
        visuals.weak_text_color = Some(self.muted);
        visuals.hyperlink_color = self.accent;
        visuals.extreme_bg_color = self.lane;
        visuals.text_edit_bg_color = Some(self.lane);
        visuals.faint_bg_color = self.lane;
        visuals.widgets.noninteractive.fg_stroke.color = self.ink;
        visuals.widgets.noninteractive.bg_fill = self.lane;
        visuals.widgets.noninteractive.weak_bg_fill = self.lane;
        let hover = self.ui_fill(0.14);
        for (widget, fill) in [
            (&mut visuals.widgets.inactive, self.lane),
            (&mut visuals.widgets.hovered, hover),
            (&mut visuals.widgets.active, hover),
            (&mut visuals.widgets.open, hover),
        ] {
            widget.fg_stroke.color = self.ink;
            widget.bg_fill = fill;
            widget.weak_bg_fill = fill;
        }
        apply_workspace_accent(visuals, self);
    }

    /// Shade a matching UI surface without lowering the ink contrast below the text minimum.
    pub fn ui_fill(self, amount: f32) -> Color32 {
        blend_for_contrast(
            self.chrome.lerp_to_gamma(self.ink, amount),
            self.chrome,
            self.ink,
            CustomTheme::MIN_CONTRAST,
        )
    }

    pub fn has_dark_chrome(self) -> bool {
        contrast_ratio(Color32::WHITE, self.chrome) > contrast_ratio(Color32::BLACK, self.chrome)
    }

    pub fn chrome_mode(self, mode: ThemeMode) -> ThemeMode {
        if self.follows_page {
            match (self.has_dark_chrome(), mode.is_dark()) {
                (true, false) => ThemeMode::Dark,
                (false, true) => ThemeMode::Light,
                _ => mode,
            }
        } else {
            mode
        }
    }

    pub fn has_dark_paper(self) -> bool {
        self.paper.intensity() < 0.5
    }

    pub fn paper_selection(self) -> Color32 {
        self.selection
    }

    pub fn new(mode: ThemeMode) -> Self {
        let selection = default_page_selection(mode);
        let accent = accent_color(mode.is_dark());
        match mode {
            ThemeMode::Light => Self {
                follows_page: false,
                details: ThemeDetails::AUTO,
                chrome: Color32::from_rgb(246, 246, 247),
                canvas: Color32::from_rgb(238, 238, 241),
                paper: Color32::WHITE,
                ink: Color32::from_rgb(28, 28, 30),
                paper_ink: Color32::from_rgb(28, 28, 30),
                muted: Color32::from_rgb(110, 110, 115),
                paper_muted: Color32::from_rgb(110, 110, 115),
                line: Color32::from_rgb(218, 218, 222),
                lane: Color32::from_rgb(242, 244, 248),
                outline: accent,
                accent,
                selection,
            },
            ThemeMode::Dark => Self {
                follows_page: false,
                details: ThemeDetails::AUTO,
                chrome: Color32::from_rgb(44, 44, 46),
                canvas: Color32::from_rgb(28, 28, 30),
                paper: DARK_PAPER,
                ink: Color32::from_rgb(242, 242, 247),
                paper_ink: Color32::from_rgb(242, 242, 247),
                muted: Color32::from_rgb(152, 152, 157),
                paper_muted: Color32::from_rgb(152, 152, 157),
                line: Color32::from_rgb(72, 72, 74),
                lane: Color32::from_rgb(38, 38, 40),
                outline: accent,
                accent,
                selection,
            },
            ThemeMode::DarkWithLightPage => Self {
                follows_page: false,
                details: ThemeDetails::AUTO,
                chrome: Color32::from_rgb(44, 44, 46),
                canvas: Color32::from_rgb(28, 28, 30),
                paper: Color32::WHITE,
                ink: Color32::from_rgb(242, 242, 247),
                paper_ink: Color32::from_rgb(28, 28, 30),
                muted: Color32::from_rgb(152, 152, 157),
                paper_muted: Color32::from_rgb(110, 110, 115),
                line: Color32::from_rgb(72, 72, 74),
                lane: Color32::from_rgb(38, 38, 40),
                outline: accent,
                accent,
                selection,
            },
        }
    }
}
