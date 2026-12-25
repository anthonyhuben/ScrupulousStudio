//! Document-level element defaults, independent of UI and font discovery.
use crate::{Document, Element, Error, Paragraph, TextStyle, TitleAlignment};
use serde::{Deserialize, Serialize};

/// A paragraph-specific Final Draft formatting adjustment. Distances are
/// stored as fixed point values so imported XML survives document equality and
/// serialization without floating point drift.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ParagraphFormatOverride {
    pub hidden_text: bool,
    pub alignment: Option<TitleAlignment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uppercase: Option<bool>,
    /// Thousandths of an inch. First-line indent is relative to the left edge.
    pub first_indent_milli_inches: Option<i32>,
    /// Thousandths of an inch from the paper's left edge.
    pub left_indent_milli_inches: Option<i32>,
    pub right_indent_milli_inches: Option<i32>,
    /// Hundredths of a point.
    pub space_before_centi_points: Option<i32>,
    /// Hundredths, where 100 is single spacing.
    pub spacing_hundredths: Option<u16>,
    pub starts_new_page: Option<bool>,
}

/// An element's outline hierarchy in a Final Draft screenplay.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ElementOutline {
    pub level: u8,
    pub can_hide: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ElementDefinition {
    pub name: String,
    pub paginate_as: Element,
    pub next_element: String,
    pub start_new_page: bool,
    pub shortcut: Option<u8>,
    pub font_size: f32,
    pub style: TextStyle,
    pub uppercase: bool,
    pub alignment: TitleAlignment,
    pub spacing: f32,
    pub space_before: f32,
    /// Absolute left and right text positions, in inches from the paper's left edge.
    pub left: f32,
    pub right: f32,
    /// First-line indent in inches relative to `left`. Negative values create a
    /// hanging indent, as used by MLA Works Cited entries.
    pub first_line_indent: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outline: Option<ElementOutline>,
}
impl Default for ElementDefinition {
    fn default() -> Self {
        Self {
            name: "General".into(),
            paginate_as: Element::General,
            next_element: "General".into(),
            start_new_page: false,
            shortcut: None,
            font_size: 12.0,
            style: TextStyle::default(),
            uppercase: false,
            alignment: TitleAlignment::Left,
            spacing: 1.0,
            space_before: 0.0,
            left: 1.5,
            right: 7.5,
            first_line_indent: 0.0,
            outline: None,
        }
    }
}
impl ElementDefinition {
    pub fn kind(&self) -> Element {
        match self.name.as_str() {
            "Note" if self.paginate_as == Element::Synopsis => Element::Synopsis,
            "General" | "Cast List" | "New Act" | "End of Act" | "Chapter Subtitle"
            | "Epigraph" | "Attribution" | "Note" => Element::General,
            "Scene Heading" | "Chapter Title" | "Part Heading" | "Section Heading" => {
                Element::SceneHeading
            }
            "Action" | "First Paragraph" | "Body Text" | "Poetry / Verse" | "Flush Paragraph"
            | "Block Quote" => Element::Action,
            "Character" => Element::Character,
            "Parenthetical" => Element::Parenthetical,
            "Dialogue" => Element::Dialogue,
            "Transition" => Element::Transition,
            "Shot" => Element::Shot,
            "Section Separator" | "Scene Break" | "Dedication" | "The End" => Element::Centered,
            "Outline Body" => Element::Synopsis,
            "Outline 1" | "Outline 2" | "Outline 3" | "Outline 4" => Element::Section,
            _ => self.paginate_as,
        }
    }
    pub fn builtin(&self) -> bool {
        standard_elements().iter().any(|d| d.name == self.name)
            || novel_elements().iter().any(|d| d.name == self.name)
            || academic_elements().iter().any(|d| d.name == self.name)
    }

    pub fn eq_ignoring_outline(&self, other: &Self) -> bool {
        if self.outline == other.outline {
            self == other
        } else {
            let mut element = self.clone();
            element.outline = other.outline;
            element == *other
        }
    }
}
pub fn default_element_name(kind: Element) -> &'static str {
    match kind {
        Element::Section => "Outline 1",
        Element::Synopsis => "Outline Body",
        _ => kind.label(),
    }
}
pub fn standard_elements() -> Vec<ElementDefinition> {
    let mut out = Vec::new();
    for (name, kind, before, left, right, alignment, next, shortcut) in [
        (
            "General",
            Element::General,
            0.0,
            1.5,
            7.5,
            TitleAlignment::Left,
            "General",
            Some(0),
        ),
        (
            "Scene Heading",
            Element::SceneHeading,
            2.0,
            1.5,
            7.5,
            TitleAlignment::Left,
            "Action",
            Some(1),
        ),
        (
            "Action",
            Element::Action,
            1.0,
            1.5,
            7.5,
            TitleAlignment::Left,
            "Action",
            Some(2),
        ),
        (
            "Character",
            Element::Character,
            1.0,
            3.5,
            7.25,
            TitleAlignment::Left,
            "Dialogue",
            Some(3),
        ),
        (
            "Parenthetical",
            Element::Parenthetical,
            0.0,
            3.0,
            5.5,
            TitleAlignment::Left,
            "Dialogue",
            Some(4),
        ),
        (
            "Dialogue",
            Element::Dialogue,
            0.0,
            2.5,
            6.0,
            TitleAlignment::Left,
            "Action",
            Some(5),
        ),
        (
            "Transition",
            Element::Transition,
            1.0,
            5.5,
            7.097,
            TitleAlignment::Right,
            "Scene Heading",
            Some(6),
        ),
        (
            "Shot",
            Element::Shot,
            1.0,
            1.5,
            7.5,
            TitleAlignment::Left,
            "Action",
            Some(7),
        ),
        (
            "Lyrics",
            Element::Lyrics,
            0.0,
            2.5,
            6.0,
            TitleAlignment::Left,
            "Lyrics",
            None,
        ),
        (
            "Cast List",
            Element::General,
            0.0,
            1.5,
            7.5,
            TitleAlignment::Left,
            "Action",
            Some(8),
        ),
        (
            "New Act",
            Element::General,
            1.0,
            1.5,
            7.5,
            TitleAlignment::Center,
            "Scene Heading",
            Some(9),
        ),
        (
            "End of Act",
            Element::General,
            1.0,
            1.5,
            7.5,
            TitleAlignment::Center,
            "New Act",
            None,
        ),
        (
            "Outline Body",
            Element::Synopsis,
            0.0,
            1.25,
            7.5,
            TitleAlignment::Left,
            "Outline Body",
            None,
        ),
        (
            "Outline 1",
            Element::Section,
            1.0,
            1.0,
            7.5,
            TitleAlignment::Left,
            "Outline Body",
            None,
        ),
        (
            "Outline 2",
            Element::Section,
            1.0,
            1.25,
            7.5,
            TitleAlignment::Left,
            "Outline Body",
            None,
        ),
        (
            "Outline 3",
            Element::Section,
            1.0,
            1.5,
            7.5,
            TitleAlignment::Left,
            "Outline Body",
            None,
        ),
        (
            "Outline 4",
            Element::Section,
            1.0,
            1.75,
            7.5,
            TitleAlignment::Left,
            "Outline Body",
            None,
        ),
    ] {
        out.push(ElementDefinition {
            name: name.into(),
            paginate_as: kind,
            next_element: next.into(),
            shortcut,
            space_before: before,
            left,
            right,
            alignment,
            uppercase: kind.uppercase(),
            style: TextStyle {
                bold: kind == Element::SceneHeading,
                italic: kind == Element::Lyrics,
                ..Default::default()
            },
            ..Default::default()
        });
    }
    out
}
/// Classic multi-camera television layout: single-spaced uppercase action and
/// double-spaced speech, with narrower speech and cue indents than a film script.
pub fn multi_cam_sitcom_elements() -> Vec<ElementDefinition> {
    let mut definitions = standard_elements();
    for definition in &mut definitions {
        match definition.name.as_str() {
            "Scene Heading" | "Action" | "Shot" => {
                definition.left = 1.25;
                definition.right = 7.25;
                definition.uppercase = true;
                definition.style.bold = false;
                definition.style.underline = definition.name == "Scene Heading";
                definition.space_before = 1.0;
            }
            "Character" => {
                definition.left = 3.25;
                definition.right = 7.25;
                definition.space_before = 1.0;
            }
            "Dialogue" | "Parenthetical" => {
                definition.left = 2.0;
                definition.right = 5.75;
                definition.spacing = 2.0;
                definition.space_before = 1.0;
                definition.uppercase = definition.name == "Parenthetical";
            }
            "New Act" | "End of Act" => {
                definition.left = 1.25;
                definition.right = 7.25;
                definition.uppercase = true;
                definition.style.underline = true;
                definition.start_new_page = definition.name == "New Act";
                definition.next_element = if definition.name == "New Act" {
                    "Scene Heading"
                } else {
                    "New Act"
                }
                .into();
            }
            _ => {}
        }
    }
    definitions
}

pub fn novel_elements() -> Vec<ElementDefinition> {
    vec![
        ElementDefinition {
            name: "Chapter Title".into(),
            paginate_as: Element::SceneHeading,
            next_element: "First Paragraph".into(),
            start_new_page: true,
            shortcut: Some(1),
            font_size: 20.0,
            style: TextStyle {
                italic: true,
                ..Default::default()
            },
            uppercase: false,
            alignment: TitleAlignment::Center,
            spacing: 1.0,
            space_before: 3.0,
            left: 1.5,
            right: 7.0,
            first_line_indent: 0.0,
            outline: None,
        },
        ElementDefinition {
            name: "Chapter Subtitle".into(),
            paginate_as: Element::General,
            next_element: "First Paragraph".into(),
            start_new_page: false,
            shortcut: Some(2),
            font_size: 16.0,
            style: TextStyle {
                italic: false,
                ..Default::default()
            },
            uppercase: false,
            alignment: TitleAlignment::Center,
            spacing: 1.0,
            space_before: 2.5,
            left: 1.5,
            right: 7.0,
            first_line_indent: 0.0,
            outline: None,
        },
        ElementDefinition {
            name: "Part Heading".into(),
            paginate_as: Element::SceneHeading,
            next_element: "Chapter Title".into(),
            start_new_page: true,
            shortcut: Some(3),
            font_size: 22.0,
            style: TextStyle {
                bold: true,
                ..Default::default()
            },
            uppercase: true,
            alignment: TitleAlignment::Center,
            spacing: 1.0,
            space_before: 4.0,
            left: 1.5,
            right: 7.0,
            first_line_indent: 0.0,
            outline: None,
        },
        ElementDefinition {
            name: "First Paragraph".into(),
            paginate_as: Element::Action,
            next_element: "Body Text".into(),
            start_new_page: false,
            shortcut: Some(4),
            font_size: 12.0,
            style: TextStyle::default(),
            uppercase: false,
            alignment: TitleAlignment::Justify,
            spacing: 1.7,
            space_before: 0.0,
            left: 1.5,
            right: 7.0,
            first_line_indent: 0.0,
            outline: None,
        },
        ElementDefinition {
            name: "Body Text".into(),
            paginate_as: Element::Action,
            next_element: "Body Text".into(),
            start_new_page: false,
            shortcut: Some(5),
            font_size: 12.0,
            style: TextStyle::default(),
            uppercase: false,
            alignment: TitleAlignment::Justify,
            spacing: 1.7,
            space_before: 0.0,
            left: 1.5,
            right: 7.0,
            first_line_indent: 0.25,
            outline: None,
        },
        ElementDefinition {
            name: "Poetry / Verse".into(),
            paginate_as: Element::Action,
            next_element: "Poetry / Verse".into(),
            start_new_page: false,
            shortcut: Some(6),
            font_size: 11.5,
            style: TextStyle {
                italic: true,
                ..Default::default()
            },
            uppercase: false,
            alignment: TitleAlignment::Left,
            spacing: 1.0,
            space_before: 0.8,
            left: 1.75,
            right: 6.75,
            first_line_indent: 0.0,
            outline: None,
        },
        ElementDefinition {
            name: "Flush Paragraph".into(),
            paginate_as: Element::Action,
            next_element: "Body Text".into(),
            start_new_page: false,
            shortcut: Some(7),
            font_size: 12.0,
            style: TextStyle::default(),
            uppercase: false,
            alignment: TitleAlignment::Justify,
            spacing: 1.7,
            space_before: 0.5,
            left: 1.5,
            right: 7.0,
            first_line_indent: 0.0,
            outline: None,
        },
        ElementDefinition {
            name: "Scene Break".into(),
            paginate_as: Element::Centered,
            next_element: "First Paragraph".into(),
            start_new_page: false,
            shortcut: Some(8),
            font_size: 13.0,
            style: TextStyle {
                bold: true,
                ..Default::default()
            },
            uppercase: false,
            alignment: TitleAlignment::Center,
            spacing: 1.0,
            space_before: 1.8,
            left: 1.5,
            right: 7.0,
            first_line_indent: 0.0,
            outline: None,
        },
        ElementDefinition {
            name: "Block Quote".into(),
            paginate_as: Element::Action,
            next_element: "Body Text".into(),
            start_new_page: false,
            shortcut: Some(9),
            font_size: 11.0,
            style: TextStyle {
                italic: true,
                ..Default::default()
            },
            uppercase: false,
            alignment: TitleAlignment::Left,
            spacing: 1.0,
            space_before: 1.0,
            left: 1.5,
            right: 7.0,
            first_line_indent: 0.0,
            outline: None,
        },
        ElementDefinition {
            name: "Epigraph".into(),
            paginate_as: Element::General,
            next_element: "First Paragraph".into(),
            start_new_page: false,
            shortcut: None,
            font_size: 11.5,
            style: TextStyle {
                italic: true,
                ..Default::default()
            },
            uppercase: false,
            alignment: TitleAlignment::Center,
            spacing: 1.0,
            space_before: 1.5,
            left: 1.5,
            right: 7.0,
            first_line_indent: 0.0,
            outline: None,
        },
        ElementDefinition {
            name: "Attribution".into(),
            paginate_as: Element::General,
            next_element: "First Paragraph".into(),
            start_new_page: false,
            shortcut: None,
            font_size: 10.5,
            style: TextStyle::default(),
            uppercase: false,
            alignment: TitleAlignment::Right,
            spacing: 1.0,
            space_before: 0.5,
            left: 2.0,
            right: 7.0,
            first_line_indent: 0.0,
            outline: None,
        },
        ElementDefinition {
            name: "Dedication".into(),
            paginate_as: Element::Centered,
            next_element: "First Paragraph".into(),
            start_new_page: true,
            shortcut: None,
            font_size: 13.0,
            style: TextStyle {
                italic: true,
                ..Default::default()
            },
            uppercase: false,
            alignment: TitleAlignment::Center,
            spacing: 1.0,
            space_before: 5.0,
            left: 1.5,
            right: 7.0,
            first_line_indent: 0.0,
            outline: None,
        },
        ElementDefinition {
            name: "The End".into(),
            paginate_as: Element::Centered,
            next_element: "Body Text".into(),
            start_new_page: false,
            shortcut: None,
            font_size: 14.0,
            style: TextStyle {
                bold: true,
                ..Default::default()
            },
            uppercase: false,
            alignment: TitleAlignment::Center,
            spacing: 1.0,
            space_before: 3.0,
            left: 1.5,
            right: 7.0,
            first_line_indent: 0.0,
            outline: None,
        },
        ElementDefinition {
            name: "Note".into(),
            paginate_as: Element::General,
            next_element: "Body Text".into(),
            start_new_page: false,
            shortcut: None,
            font_size: 10.5,
            style: TextStyle {
                italic: true,
                ..Default::default()
            },
            uppercase: false,
            alignment: TitleAlignment::Left,
            spacing: 1.0,
            space_before: 0.5,
            left: 1.5,
            right: 7.0,
            first_line_indent: 0.0,
            outline: None,
        },
    ]
}

/// MLA-style paragraph presets for Academic Writing documents.
/// The previous novel defaults, used to recognize unchanged styles in older files.
fn previous_novel_elements() -> Vec<ElementDefinition> {
    let mut elements = novel_elements();
    for d in &mut elements {
        if d.left == 1.5 && d.right == 7.0 {
            d.left = 1.0;
            d.right = 7.5;
        }
        match d.name.as_str() {
            "Chapter Title" => {
                d.font_size = 18.0;
                d.style = TextStyle {
                    bold: true,
                    ..Default::default()
                };
            }
            "Chapter Subtitle" => {
                d.font_size = 14.0;
                d.style.italic = true;
                d.space_before = 1.0;
            }
            "First Paragraph" => {
                d.alignment = TitleAlignment::Left;
                d.spacing = 1.15;
                d.space_before = 1.0;
            }
            "Body Text" => {
                d.alignment = TitleAlignment::Left;
                d.spacing = 1.15;
                d.first_line_indent = 1.0;
            }
            "Flush Paragraph" => {
                d.alignment = TitleAlignment::Left;
                d.spacing = 1.15;
            }
            _ => {}
        }
    }
    elements
}

fn updated_novel_element(definition: &ElementDefinition) -> Option<ElementDefinition> {
    use std::sync::OnceLock;
    static DEFAULTS: OnceLock<(Vec<ElementDefinition>, Vec<ElementDefinition>)> = OnceLock::new();
    let (old, new) = DEFAULTS.get_or_init(|| (previous_novel_elements(), novel_elements()));
    let index = old.iter().position(|d| d == definition)?;
    (old[index] != new[index]).then(|| new[index].clone())
}

pub fn academic_elements() -> Vec<ElementDefinition> {
    #[allow(clippy::too_many_arguments)]
    fn entry(
        name: &str,
        paginate_as: Element,
        next: &str,
        alignment: TitleAlignment,
        left: f32,
        right: f32,
        first_line_indent: f32,
        style: TextStyle,
    ) -> ElementDefinition {
        ElementDefinition {
            name: name.into(),
            paginate_as,
            next_element: next.into(),
            start_new_page: false,
            shortcut: None,
            font_size: 12.0,
            style,
            uppercase: false,
            alignment,
            spacing: 2.0,
            space_before: 0.0,
            left,
            right,
            first_line_indent,
            outline: None,
        }
    }

    let left = 1.0;
    let right = 7.5;
    let regular = TextStyle::default();
    let mut definitions = vec![
        entry(
            "MLA Name",
            Element::General,
            "MLA Instructor",
            TitleAlignment::Left,
            left,
            right,
            0.0,
            regular,
        ),
        entry(
            "MLA Instructor",
            Element::General,
            "MLA Course",
            TitleAlignment::Left,
            left,
            right,
            0.0,
            regular,
        ),
        entry(
            "MLA Course",
            Element::General,
            "MLA Date",
            TitleAlignment::Left,
            left,
            right,
            0.0,
            regular,
        ),
        entry(
            "MLA Date",
            Element::General,
            "Paper Title",
            TitleAlignment::Left,
            left,
            right,
            0.0,
            regular,
        ),
        entry(
            "Paper Title",
            Element::General,
            "First Paragraph",
            TitleAlignment::Center,
            left,
            right,
            0.0,
            regular,
        ),
        entry(
            "First Paragraph",
            Element::Action,
            "Body Text",
            TitleAlignment::Left,
            left,
            right,
            0.5,
            regular,
        ),
        entry(
            "Body Text",
            Element::Action,
            "Body Text",
            TitleAlignment::Left,
            left,
            right,
            0.5,
            regular,
        ),
        entry(
            "Section Heading",
            Element::SceneHeading,
            "Body Text",
            TitleAlignment::Left,
            left,
            right,
            0.0,
            TextStyle {
                bold: true,
                ..TextStyle::default()
            },
        ),
        entry(
            "Block Quote",
            Element::Action,
            "Body Text",
            TitleAlignment::Left,
            1.5,
            right,
            0.0,
            regular,
        ),
        entry(
            "Notes Heading",
            Element::General,
            "Notes Entry",
            TitleAlignment::Center,
            left,
            right,
            0.0,
            regular,
        ),
        entry(
            "Notes Entry",
            Element::General,
            "Notes Entry",
            TitleAlignment::Left,
            left,
            right,
            0.5,
            regular,
        ),
        entry(
            "Works Cited Heading",
            Element::General,
            "Works Cited Entry",
            TitleAlignment::Center,
            left,
            right,
            0.0,
            regular,
        ),
        entry(
            "Works Cited Entry",
            Element::General,
            "Works Cited Entry",
            TitleAlignment::Left,
            1.5,
            right,
            -0.5,
            regular,
        ),
    ];
    for name in ["Notes Heading", "Works Cited Heading"] {
        if let Some(definition) = definitions.iter_mut().find(|d| d.name == name) {
            definition.start_new_page = true;
        }
    }
    definitions
}

impl Document {
    pub fn element_name<'a>(&'a self, p: &'a Paragraph) -> &'a str {
        if let Some(def) = p.definition.as_deref() {
            return def;
        }
        if self.kind.is_novel() {
            match p.kind {
                Element::SceneHeading => "Chapter Title",
                Element::Action => "Body Text",
                Element::Centered => "Scene Break",
                Element::General => "Chapter Subtitle",
                _ => default_element_name(p.kind),
            }
        } else if self.kind.is_academic_writing() {
            match p.kind {
                Element::SceneHeading => "Section Heading",
                Element::Action => "Body Text",
                Element::Centered => "Works Cited Heading",
                Element::General => "MLA Name",
                _ => default_element_name(p.kind),
            }
        } else {
            default_element_name(p.kind)
        }
    }
    pub fn element_definition(&self, name: &str) -> Option<&ElementDefinition> {
        self.element_definitions.iter().find(|d| d.name == name)
    }
    pub fn element_format(&self, p: &Paragraph) -> ElementDefinition {
        self.element_format_ref(p).into_owned()
    }
    /// Borrow document defaults when no paragraph-specific adjustment is needed.
    pub fn element_format_ref(&self, p: &Paragraph) -> std::borrow::Cow<'_, ElementDefinition> {
        let mut format = self
            .element_definitions
            .iter()
            .find(|d| d.name == self.element_name(p))
            .map(|d| {
                if self.kind.is_novel()
                    && let Some(updated) = updated_novel_element(d)
                {
                    std::borrow::Cow::Owned(updated)
                } else {
                    std::borrow::Cow::Borrowed(d)
                }
            })
            .unwrap_or_else(|| {
                std::borrow::Cow::Owned(ElementDefinition {
                    name: p.kind.label().into(),
                    paginate_as: p.kind,
                    next_element: default_element_name(p.kind.after_enter()).into(),
                    alignment: if p.kind == Element::Centered {
                        TitleAlignment::Center
                    } else {
                        TitleAlignment::Left
                    },
                    uppercase: p.kind.uppercase(),
                    space_before: 1.0,
                    ..Default::default()
                })
            });
        if p.kind == Element::General
            && let Some(level) = p.markup_heading_level
        {
            let format = format.to_mut();
            format.font_size =
                [22.0, 18.0, 16.0, 14.0, 13.0, 12.0][usize::from(level.saturating_sub(1).min(5))];
            format.style.bold = true;
            format.space_before = 1.0;
            format.outline = Some(ElementOutline {
                level: level.clamp(1, 6),
                can_hide: true,
            });
        }
        if let Some(override_format) = &p.format_override {
            let format = format.to_mut();
            if override_format.hidden_text {
                format.paginate_as = Element::Synopsis;
            }
            if let Some(alignment) = override_format.alignment {
                format.alignment = alignment;
            }
            if let Some(uppercase) = override_format.uppercase {
                format.uppercase = uppercase;
            }
            if let Some(value) = override_format.first_indent_milli_inches {
                format.first_line_indent = value as f32 / 1000.0;
            }
            if let Some(value) = override_format.left_indent_milli_inches {
                format.left = value as f32 / 1000.0;
            }
            if let Some(value) = override_format.right_indent_milli_inches {
                format.right = value as f32 / 1000.0;
            }
            if let Some(value) = override_format.space_before_centi_points {
                format.space_before = value as f32 / 100.0 / format.font_size;
            }
            if let Some(value) = override_format.spacing_hundredths {
                format.spacing = value as f32 / 100.0;
            }
            if let Some(value) = override_format.starts_new_page {
                format.start_new_page = value;
            }
        }
        if self.uses_scene_heading_preferences(p)
            && p.format_override
                .as_ref()
                .is_none_or(|format| format.space_before_centi_points.is_none())
            && format.space_before != self.writer_preferences.scene_heading_spacing as f32
        {
            format.to_mut().space_before = self.writer_preferences.scene_heading_spacing as f32;
        }
        format
    }
    pub fn paragraph_style(&self, p: &Paragraph) -> TextStyle {
        let mut style = if p.style_override {
            p.style
        } else {
            self.element_format_ref(p).style
        };
        if self.uses_scene_heading_preferences(p) && !p.style_override {
            style.bold = self.writer_preferences.bold_scene_headings;
            style.underline = self.writer_preferences.underline_scene_headings;
        }
        style
    }
    fn uses_scene_heading_preferences(&self, p: &Paragraph) -> bool {
        self.kind.is_screenplay()
            && p.kind == Element::SceneHeading
            && self.element_name(p) == Element::SceneHeading.label()
    }
    pub fn paragraph_text(&self, p: &Paragraph) -> String {
        if self.element_format_ref(p).uppercase {
            p.text.to_uppercase()
        } else {
            p.text.clone()
        }
    }
    pub(crate) fn validate_elements(&self) -> Result<(), Error> {
        if self.element_definitions.is_empty() || self.element_definitions.len() > 128 {
            return Err(Error("A document needs 1–128 element definitions".into()));
        }
        let mut names = std::collections::BTreeSet::new();
        let mut shortcuts = std::collections::BTreeSet::new();
        for d in &self.element_definitions {
            if d.name.trim().is_empty()
                || d.name.len() > 64
                || d.name.contains(['\n', '\0'])
                || !names.insert(&d.name)
            {
                return Err(Error("Element names must be unique and nonempty".into()));
            }
            if ![d.font_size, d.spacing, d.space_before, d.left, d.right]
                .into_iter()
                .all(f32::is_finite)
                || !(6.0..=36.0).contains(&d.font_size)
                || !(0.5..=3.0).contains(&d.spacing)
                || !(0.0..=6.0).contains(&d.space_before)
                || d.left < 0.0
                || d.right > 8.5
                || d.right - d.left < 0.25
            {
                return Err(Error("Invalid font size, spacing or indents".into()));
            }
            if d.shortcut.is_some_and(|n| n > 9 || !shortcuts.insert(n)) {
                return Err(Error(
                    "Element shortcuts must be unique digits from 0–9".into(),
                ));
            }
        }
        if self
            .element_definitions
            .iter()
            .any(|d| !names.contains(&d.next_element))
        {
            return Err(Error("Next Element references a missing element".into()));
        }
        if self.paragraphs.iter().any(|p| {
            p.definition
                .as_ref()
                .is_some_and(|name| !names.contains(name))
        }) {
            return Err(Error(
                "Paragraph references a missing element definition".into(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod novel_style_tests {
    use super::*;

    #[test]
    fn unchanged_legacy_styles_upgrade_without_overwriting_custom_styles() {
        let mut doc = Document::new_novel();
        doc.element_definitions = previous_novel_elements();
        let mut paragraph = Paragraph::new(10, Element::Action, "Text");
        paragraph.definition = Some("Body Text".into());
        let format = doc.element_format_ref(&paragraph);
        assert_eq!(format.alignment, TitleAlignment::Justify);
        assert_eq!(format.first_line_indent, 0.25);
        drop(format);
        if let Some(body) = doc
            .element_definitions
            .iter_mut()
            .find(|d| d.name == "Body Text")
        {
            body.font_size = 13.0;
        }
        let format = doc.element_format_ref(&paragraph);
        assert_eq!(format.font_size, 13.0);
        assert_eq!(format.alignment, TitleAlignment::Left);
    }
}
