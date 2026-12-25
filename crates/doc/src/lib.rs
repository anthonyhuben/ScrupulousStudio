//! Screenplay data independent of the UI and file formats. All identifiers are stable.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
mod elements;
mod gender;
pub use gender::{Gender, GenderAnalysis, GenderCharacter, GenderTotals};
mod revisions;
pub use revisions::*;
mod smart_types;
pub use smart_types::{SmartCategory, SmartOrder, SmartTypes};
mod pitch_deck;
mod story;
mod storyboard;
pub use pitch_deck::{
    MAX_PITCH_DECK_OVERLAYS, PitchDeck, PitchDeckBounds, PitchDeckImage, PitchDeckLayout,
    PitchDeckObject, PitchDeckObjectAppearance, PitchDeckObjectKind, PitchDeckOverlay,
    PitchDeckOverlayKind, PitchDeckSlide, PitchDeckSlideKind, PitchDeckTextAlign,
    PitchDeckTextField, PitchDeckTextRun, PitchDeckTheme,
};
pub use storyboard::{
    BezierHandles, DrawingTool, Storyboard, StoryboardScene, StoryboardShot, VectorShape,
};
mod templates;
mod title;
mod writer_preferences;
pub use elements::{
    ElementDefinition, ElementOutline, ParagraphFormatOverride, academic_elements,
    default_element_name, multi_cam_sitcom_elements, novel_elements, standard_elements,
};
pub use story::{
    DocumentKind, Library, Project, ProjectDocument, SceneActOne, SceneActThree, SceneActTwo,
    SceneMapping, SceneProduction, SceneThreeAct, ScheduleEntry, ScriptVersion, StoryEmbryo, Tag,
};
pub use templates::DocumentTemplate;
pub use title::{TitleAlignment, TitleField, TitleFormat, TitleImage, TitleImageAlignment};
pub use writer_preferences::{
    AutocorrectReplacement, DefaultSaveFormat, DisplayFontWeights, NovelFont, ProofreadingTimer,
    ScreenplayCompletionMode, ScreenplayFont, WriterPreferences,
};

pub const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_PARAGRAPHS: usize = 50_000;
pub const MAX_SAVED_VERSIONS: usize = 50;
pub type Id = u64;

/// The last insertion point recorded for reopening a document in the editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedCursorPosition {
    pub paragraph: Id,
    pub offset: usize,
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct Error(pub String);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Element {
    SceneHeading,
    #[default]
    Action,
    Character,
    Dialogue,
    Parenthetical,
    Transition,
    Shot,
    General,
    Centered,
    Lyrics,
    Section,
    Synopsis,
    PageBreak,
}

impl Element {
    pub const EDITABLE: [Self; 10] = [
        Self::SceneHeading,
        Self::Action,
        Self::Character,
        Self::Dialogue,
        Self::Parenthetical,
        Self::Transition,
        Self::Shot,
        Self::General,
        Self::Centered,
        Self::Lyrics,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::SceneHeading => "Scene Heading",
            Self::Action => "Action",
            Self::Character => "Character",
            Self::Dialogue => "Dialogue",
            Self::Parenthetical => "Parenthetical",
            Self::Transition => "Transition",
            Self::Shot => "Shot",
            Self::General => "General",
            Self::Centered => "Centered",
            Self::Lyrics => "Lyrics",
            Self::Section => "Section",
            Self::Synopsis => "Synopsis",
            Self::PageBreak => "Page Break",
        }
    }
    pub fn after_enter(self) -> Self {
        match self {
            Self::Character | Self::Parenthetical => Self::Dialogue,
            Self::Dialogue => Self::Action,
            _ => Self::Action,
        }
    }
    pub fn after_tab(self) -> Self {
        match self {
            Self::SceneHeading => Self::Action,
            Self::Action => Self::Character,
            Self::Character => Self::Transition,
            Self::Parenthetical => Self::Dialogue,
            Self::Dialogue => Self::Parenthetical,
            Self::Transition => Self::SceneHeading,
            _ => Self::Action,
        }
    }
    pub fn before_tab(self) -> Self {
        match self {
            Self::SceneHeading => Self::Transition,
            Self::Action => Self::SceneHeading,
            Self::Character => Self::Action,
            Self::Parenthetical => Self::Dialogue,
            Self::Dialogue => Self::Parenthetical,
            Self::Transition => Self::Character,
            _ => Self::Action,
        }
    }
    pub fn is_printed(self) -> bool {
        !matches!(self, Self::Section | Self::Synopsis | Self::PageBreak)
    }
    pub fn uppercase(self) -> bool {
        matches!(
            self,
            Self::SceneHeading | Self::Character | Self::Transition | Self::Shot
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Color(pub u8, pub u8, pub u8);
impl Default for Color {
    fn default() -> Self {
        Self(89, 130, 142)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextStyle {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub highlight: bool,
}

impl TextStyle {
    pub fn intersection(self, other: Self) -> Self {
        Self {
            bold: self.bold && other.bold,
            italic: self.italic && other.italic,
            underline: self.underline && other.underline,
            strikethrough: self.strikethrough && other.strikethrough,
            highlight: self.highlight && other.highlight,
        }
    }
}

pub mod emphasis;
pub mod markup;
mod text_style_range;
pub use text_style_range::TextStyleRange;

/// In/out points for a timed subtitle dialogue cue, expressed in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubtitleTiming {
    pub start_ms: u64,
    pub end_ms: u64,
}

/// Alternate takes for a single screenplay dialogue paragraph.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AlternateDialogue {
    pub variants: Vec<AlternateDialogueVariant>,
    pub selected: usize,
}

/// Text and inline formatting for one alternate take.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AlternateDialogueVariant {
    pub text: String,
    pub style: TextStyle,
    pub style_override: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub style_ranges: Vec<TextStyleRange>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub revision_ranges: Vec<RevisionRange>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deletion_marks: Vec<DeletionMark>,
}

impl AlternateDialogueVariant {
    fn from_paragraph(paragraph: &Paragraph) -> Self {
        Self {
            text: paragraph.text.clone(),
            style: paragraph.style,
            style_override: paragraph.style_override,
            style_ranges: paragraph.style_ranges.clone(),
            revision_ranges: paragraph.revision_ranges.clone(),
            deletion_marks: paragraph.deletion_marks.clone(),
        }
    }

    fn load_into(&self, paragraph: &mut Paragraph) {
        paragraph.text = self.text.clone();
        paragraph.style = self.style;
        paragraph.style_override = self.style_override;
        paragraph.style_ranges = self.style_ranges.clone();
        paragraph.revision_ranges = self.revision_ranges.clone();
        paragraph.deletion_marks = self.deletion_marks.clone();
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Paragraph {
    pub id: Id,
    pub kind: Element,
    pub text: String,
    pub style: TextStyle,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub style_ranges: Vec<TextStyleRange>,
    pub format_override: Option<ParagraphFormatOverride>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub markup_heading_level: Option<u8>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub markup_directive: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub markup_quote: bool,
    pub definition: Option<String>,
    #[serde(default = "legacy_style_override")]
    pub style_override: bool,
    pub scene_number: Option<String>,
    pub synopsis: String,
    pub color: Color,
    pub omitted: bool,
    pub revision: Option<Id>,
    pub revision_ranges: Vec<RevisionRange>,
    pub deletion_marks: Vec<DeletionMark>,
    pub dual: bool,
    /// Optional subtitle cue timing. Screenplay paragraphs leave this unset.
    pub subtitle_timing: Option<SubtitleTiming>,
    /// Alternate dialogue takes; only the selected variant is displayed and exported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alternate_dialogue: Option<AlternateDialogue>,
}
fn legacy_style_override() -> bool {
    true
}
impl Default for Paragraph {
    fn default() -> Self {
        Self {
            id: 1,
            kind: Element::Action,
            text: String::new(),
            style: TextStyle::default(),
            style_ranges: Vec::new(),
            format_override: None,
            markup_heading_level: None,
            markup_directive: false,
            markup_quote: false,
            definition: None,
            style_override: false,
            scene_number: None,
            synopsis: String::new(),
            color: Color::default(),
            omitted: false,
            revision: None,
            revision_ranges: Vec::new(),
            deletion_marks: Vec::new(),
            dual: false,
            subtitle_timing: None,
            alternate_dialogue: None,
        }
    }
}
impl Paragraph {
    pub fn has_markup_directive(&self) -> bool {
        self.markup_directive && markup::is_print_directive(&self.text)
    }

    pub fn new(id: Id, kind: Element, text: impl Into<String>) -> Self {
        Self {
            id,
            kind,
            text: text.into(),
            style: TextStyle {
                bold: kind == Element::SceneHeading,
                ..TextStyle::default()
            },
            ..Self::default()
        }
    }
    pub fn display_text(&self) -> String {
        if self.kind.uppercase() {
            self.text.to_uppercase()
        } else {
            self.text.clone()
        }
    }

    /// Save the visible paragraph state into its selected alternate take.
    pub fn sync_alternate_dialogue(&mut self) {
        let selected = self
            .alternate_dialogue
            .as_ref()
            .map(|alternatives| alternatives.selected);
        if let Some(variant) =
            selected.and_then(|index| self.alternate_dialogue.as_mut()?.variants.get_mut(index))
        {
            variant.text.clone_from(&self.text);
            variant.style = self.style;
            variant.style_override = self.style_override;
            variant.style_ranges.clone_from(&self.style_ranges);
            variant.revision_ranges.clone_from(&self.revision_ranges);
            variant.deletion_marks.clone_from(&self.deletion_marks);
        }
    }

    pub fn add_alternate_dialogue(&mut self) {
        if self.alternate_dialogue.is_none() {
            let first = AlternateDialogueVariant::from_paragraph(self);
            self.alternate_dialogue = Some(AlternateDialogue {
                variants: vec![first],
                selected: 0,
            });
        } else {
            self.sync_alternate_dialogue();
        }
        let mut next = AlternateDialogueVariant::from_paragraph(self);
        next.text.clear();
        next.style_ranges.clear();
        next.revision_ranges.clear();
        next.deletion_marks.clear();
        let Some(selected_variant) = self.alternate_dialogue.as_mut().map(|alternatives| {
            alternatives.variants.push(next);
            alternatives.selected = alternatives.variants.len() - 1;
            alternatives.variants[alternatives.selected].clone()
        }) else {
            return;
        };
        selected_variant.load_into(self);
    }

    pub fn select_alternate_dialogue(&mut self, selected: usize) {
        self.sync_alternate_dialogue();
        let selected_variant = self.alternate_dialogue.as_mut().and_then(|alternatives| {
            if selected < alternatives.variants.len() {
                alternatives.selected = selected;
                Some(alternatives.variants[selected].clone())
            } else {
                None
            }
        });
        if let Some(variant) = selected_variant {
            variant.load_into(self);
        }
    }

    pub fn delete_current_alternate_dialogue(&mut self) {
        self.sync_alternate_dialogue();
        let result = self.alternate_dialogue.as_mut().and_then(|alternatives| {
            if alternatives.variants.len() < 2 {
                return None;
            }
            let deleted = alternatives.selected;
            alternatives.variants.remove(deleted);
            if alternatives.variants.len() == 1 {
                Some((alternatives.variants[0].clone(), true))
            } else {
                alternatives.selected = deleted.min(alternatives.variants.len() - 1);
                Some((alternatives.variants[alternatives.selected].clone(), false))
            }
        });
        if let Some((variant, remove_set)) = result {
            if remove_set {
                self.alternate_dialogue = None;
            }
            variant.load_into(self);
        }
    }

    /// Remove the alternate set while keeping the currently displayed text.
    pub fn remove_alternate_dialogue(&mut self) {
        self.sync_alternate_dialogue();
        self.alternate_dialogue = None;
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TitlePage {
    pub title: String,
    pub credit: String,
    pub author: String,
    pub source: String,
    pub draft_date: String,
    pub contact: String,
    pub formats: BTreeMap<TitleField, TitleFormat>,
    pub image: Option<TitleImage>,
}

/// Header and footer content and pagination options for printed pages.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HeaderFooterSettings {
    pub header: String,
    pub footer: String,
    pub show_header: bool,
    pub show_footer: bool,
    pub header_first_page: bool,
    pub footer_first_page: bool,
    pub starting_page: u32,
}

impl Default for HeaderFooterSettings {
    fn default() -> Self {
        Self {
            header: "{{Collated Revisions}}\t\t\t{{Page}}.".into(),
            footer: String::new(),
            show_header: true,
            show_footer: false,
            header_first_page: false,
            footer_first_page: true,
            starting_page: 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub id: Id,
    pub paragraph: Id,
    pub text: String,
    pub resolved: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Beat {
    pub id: Id,
    pub title: String,
    pub body: String,
    pub color: Color,
    pub x: f32,
    pub y: f32,
    #[serde(default)]
    pub page: Option<usize>,
    pub scene: Option<Id>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Revision {
    pub id: Id,
    pub name: String,
    pub color: Color,
    pub date: String,
    pub text_color: Option<Color>,
    pub style: TextStyle,
    pub mark: String,
    pub full_draft: bool,
    pub native_id: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Paper {
    #[default]
    Letter,
    A4,
    Legal,
    A5,
    B5,
}
impl Paper {
    pub fn size(self) -> (f32, f32) {
        match self {
            Self::Letter => (612.0, 792.0),
            Self::A4 => (595.28, 841.89),
            Self::Legal => (612.0, 1008.0),
            Self::A5 => (419.53, 595.28),
            Self::B5 => (498.90, 708.66),
        }
    }

    pub const ALL: &'static [Self] = &[Self::Letter, Self::A4, Self::Legal, Self::A5, Self::B5];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Letter => "US Letter · 8.5 × 11 in",
            Self::A4 => "A4 · 210 × 297 mm",
            Self::Legal => "US Legal · 8.5 × 14 in",
            Self::A5 => "A5 · 148 × 210 mm",
            Self::B5 => "ISO B5 · 176 × 250 mm",
        }
    }

    pub fn from_points(width: f32, height: f32) -> Option<Self> {
        if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
            return None;
        }
        Self::ALL.iter().copied().min_by(|left, right| {
            let distance = |paper: Self| {
                let (paper_width, paper_height) = paper.size();
                ((width - paper_width) / paper_width).powi(2)
                    + ((height - paper_height) / paper_height).powi(2)
            };
            distance(*left).total_cmp(&distance(*right))
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FdxSource {
    pub xml: std::sync::Arc<str>,
    pub paragraph_ids: std::sync::Arc<[Id]>,
    /// The source supplied an explicit page goal that should take precedence over the page count.
    #[serde(default)]
    pub has_page_goal: bool,
    /// The editor text uses inline emphasis. The retained XML still contains literal text.
    #[serde(default)]
    pub editable_emphasis: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct FountainMetadata {
    /// Title-page keys that have no corresponding field in Studio.
    pub extra_title_fields: Vec<(String, String)>,
    /// Material hidden from the formatted screenplay but retained for Fountain export.
    pub boneyard: Vec<FountainBoneyard>,
    /// Original directory for relative print includes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub include_directory: Option<std::path::PathBuf>,
}

impl FountainMetadata {
    fn is_empty(&self) -> bool {
        self.extra_title_fields.is_empty()
            && self.boneyard.is_empty()
            && self.include_directory.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FountainBoneyard {
    /// Paragraph preceding the original comment, if any. If it is deleted, export at the end.
    pub after: Option<Id>,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageBin {
    pub id: Id,
    pub starts_inline: bool,
    pub ends_inline: bool,
    pub blocks: std::sync::Arc<Vec<StorageBinBlock>>,
    #[serde(default)]
    pub kind: StorageBinKind,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub todos: Vec<StorageBinTodo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_scene: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub created_at: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StorageBinKind {
    #[default]
    Snippet,
    Note,
    Todo,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageBinTodo {
    pub text: String,
    #[serde(default)]
    pub done: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageBinBlock {
    pub kind: Element,
    pub text: String,
    pub definition: Option<String>,
    pub style: TextStyle,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub style_ranges: Vec<TextStyleRange>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dual: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Document {
    pub writer_preferences: WriterPreferences,
    /// Last text insertion point, stored independently of draft content and undo history.
    pub saved_cursor_position: Option<SavedCursorPosition>,
    /// Words of at least four letters that occur more than once in the screenplay.
    pub script_dictionary: Vec<String>,
    /// Explicit assignments, keyed by the normalized character cue name.
    pub character_genders: BTreeMap<String, Gender>,
    pub smart_types: SmartTypes,
    pub element_definitions: Vec<ElementDefinition>,
    /// Original FDX XML and stable bindings, retained for metadata-preserving saves.
    pub fdx_source: Option<FdxSource>,
    #[serde(skip_serializing_if = "FountainMetadata::is_empty")]
    pub fountain: FountainMetadata,
    /// Base64-encoded original Highland bundle, retained for Highland re-export.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub highland_source: Option<std::sync::Arc<str>>,
    pub kind: DocumentKind,
    /// BCP 47 language tag for the document's content, when known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub storyboard: Option<Storyboard>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pitch_deck: Option<PitchDeck>,
    pub versions: Vec<ScriptVersion>,
    pub production: BTreeMap<Id, SceneProduction>,
    pub scene_mappings: BTreeMap<Id, SceneMapping>,
    /// Required story-level structure for AI screenplay planning, when one has been supplied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub story_embryo: Option<StoryEmbryo>,
    pub tags: Vec<Tag>,
    pub schedule: Vec<ScheduleEntry>,
    pub title_page: TitlePage,
    pub paragraphs: Vec<Paragraph>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub storage_bins: Vec<StorageBin>,
    pub notes: Vec<Note>,
    pub beats: Vec<Beat>,
    pub revisions: Vec<Revision>,
    pub active_revision: Option<Id>,
    pub revision_settings: RevisionSettings,
    pub scene_number_settings: SceneNumberSettings,
    pub more_continues: MoreContinuesSettings,
    pub header_footer: HeaderFooterSettings,
    pub locked_pages: Vec<LockedPage>,
    pub paper: Paper,
    pub show_scene_numbers: bool,
    pub scene_numbers_locked: bool,
    pub include_title_page: bool,
    #[serde(alias = "word_goal")]
    pub page_goal: usize,
    pub next_id: Id,
}
impl Default for Document {
    fn default() -> Self {
        Self {
            writer_preferences: WriterPreferences::default(),
            saved_cursor_position: None,
            script_dictionary: Vec::new(),
            element_definitions: standard_elements(),
            character_genders: BTreeMap::new(),
            smart_types: SmartTypes::default(),
            fdx_source: None,
            fountain: FountainMetadata::default(),
            highland_source: None,
            production: BTreeMap::new(),
            scene_mappings: BTreeMap::new(),
            story_embryo: None,
            kind: DocumentKind::Screenplay,
            language: None,
            storyboard: None,
            pitch_deck: None,
            tags: Vec::new(),
            schedule: Vec::new(),
            versions: Vec::new(),
            title_page: TitlePage {
                title: "Untitled Screenplay".into(),
                credit: "Written by".into(),
                ..TitlePage::default()
            },
            paragraphs: vec![Paragraph::default()],
            storage_bins: Vec::new(),
            notes: Vec::new(),
            beats: Vec::new(),
            revisions: Vec::new(),
            active_revision: None,
            revision_settings: RevisionSettings::default(),
            scene_number_settings: SceneNumberSettings::default(),
            more_continues: MoreContinuesSettings::default(),
            header_footer: HeaderFooterSettings::default(),
            locked_pages: Vec::new(),
            paper: Paper::Letter,
            show_scene_numbers: false,
            scene_numbers_locked: false,
            include_title_page: false,
            page_goal: 110,
            next_id: 2,
        }
    }
}

impl Document {
    /// Resolve the original novel header to the chapter and page number layout.
    pub fn running_header_template(&self) -> &str {
        if self.kind.is_novel() && self.header_footer.header == "\t\t{{Page}}" {
            "\t{{Chapter}}\t{{Page}}"
        } else {
            &self.header_footer.header
        }
    }

    /// The chapter label and optional subtitle in a combined chapter heading.
    pub fn chapter_heading_parts<'a>(&self, text: &'a str) -> (&'a str, Option<&'a str>) {
        let text = text.trim();
        if let Some((label, subtitle)) = text.split_once(". ") {
            let mut words = label.split_whitespace();
            let prefix = words.next().unwrap_or("");
            if (prefix.eq_ignore_ascii_case("chapter")
                || prefix.eq_ignore_ascii_case("book")
                || prefix.eq_ignore_ascii_case("stave"))
                && words.count() == 1
                && !subtitle.trim().is_empty()
            {
                return (label.trim(), Some(subtitle.trim()));
            }
        }
        (text, None)
    }
}

impl Document {
    pub fn new_novel() -> Self {
        Self {
            kind: DocumentKind::Novel,
            element_definitions: novel_elements(),
            title_page: TitlePage {
                title: "Book Title".into(),
                credit: "By".into(),
                ..TitlePage::default()
            },
            header_footer: HeaderFooterSettings {
                header: "\t{{Chapter}}\t{{Page}}".into(),
                footer: String::new(),
                show_header: true,
                header_first_page: false,
                show_footer: false,
                footer_first_page: false,
                starting_page: 1,
            },
            more_continues: MoreContinuesSettings {
                automatic_character_continued: false,
                dialogue_more: false,
                dialogue_continued: false,
                scene_bottom: false,
                scene_top: false,
                scene_number: false,
                font_family: NovelFont::ScrupulousNovel.family_name().into(),
                ..MoreContinuesSettings::default()
            },
            include_title_page: true,
            paragraphs: vec![
                Paragraph {
                    id: 1,
                    kind: Element::SceneHeading,
                    definition: Some("Chapter Title".into()),
                    text: "Chapter One".into(),
                    ..Paragraph::default()
                },
                Paragraph {
                    id: 2,
                    kind: Element::Action,
                    definition: Some("First Paragraph".into()),
                    text: "Opening Paragraph".into(),
                    ..Paragraph::default()
                },
            ],
            next_id: 3,
            page_goal: 300,
            ..Self::default()
        }
    }

    /// Creates a blank MLA-style Academic Writing document.
    pub fn new_academic_writing() -> Self {
        Self {
            writer_preferences: WriterPreferences {
                academic_font: NovelFont::ScrupulousAcademic,
                ..WriterPreferences::default()
            },
            element_definitions: academic_elements(),
            kind: DocumentKind::AcademicWriting,
            title_page: TitlePage {
                title: "Untitled Academic Paper".into(),
                ..TitlePage::default()
            },
            header_footer: HeaderFooterSettings {
                header: "{{Last Name}} {{Page}}".into(),
                footer: String::new(),
                show_header: true,
                show_footer: false,
                header_first_page: true,
                footer_first_page: false,
                starting_page: 1,
            },
            paragraphs: vec![
                Paragraph {
                    id: 1,
                    kind: Element::General,
                    definition: Some("MLA Name".into()),
                    text: "Your Name".into(),
                    ..Paragraph::default()
                },
                Paragraph {
                    id: 2,
                    kind: Element::General,
                    definition: Some("MLA Instructor".into()),
                    text: "Instructor Name".into(),
                    ..Paragraph::default()
                },
                Paragraph {
                    id: 3,
                    kind: Element::General,
                    definition: Some("MLA Course".into()),
                    text: "Course Name and Number".into(),
                    ..Paragraph::default()
                },
                Paragraph {
                    id: 4,
                    kind: Element::General,
                    definition: Some("MLA Date".into()),
                    text: "Day Month Year".into(),
                    ..Paragraph::default()
                },
                Paragraph {
                    id: 5,
                    kind: Element::General,
                    definition: Some("Paper Title".into()),
                    text: "Paper Title".into(),
                    ..Paragraph::default()
                },
                Paragraph {
                    id: 6,
                    kind: Element::Action,
                    definition: Some("First Paragraph".into()),
                    text: "Start writing your paper here.".into(),
                    ..Paragraph::default()
                },
                Paragraph {
                    id: 7,
                    kind: Element::General,
                    definition: Some("Works Cited Heading".into()),
                    text: "Works Cited".into(),
                    ..Paragraph::default()
                },
                Paragraph {
                    id: 8,
                    kind: Element::General,
                    definition: Some("Works Cited Entry".into()),
                    text: String::new(),
                    ..Paragraph::default()
                },
            ],
            paper: Paper::Letter,
            include_title_page: false,
            next_id: 9,
            page_goal: 10,
            ..Self::default()
        }
    }
}

/// Returns rounded word count as formatted in standard novel manuscripts (William Shunn manuscript format).
/// Nearest 1,000 words from 10,000 words up ("about 75,000 words"), nearest 100 below that.
pub fn round_manuscript_words(n: usize) -> String {
    if n >= 10000 {
        let rounded = ((n + 500) / 1000) * 1000;
        format!("about {} words", format_number_with_commas(rounded))
    } else if n >= 100 {
        let rounded = ((n + 50) / 100) * 100;
        format!("about {} words", format_number_with_commas(rounded))
    } else {
        format!("{} words", n)
    }
}

fn format_number_with_commas(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    let chars: Vec<char> = s.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        if i > 0 && (chars.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(*c);
    }
    out
}

#[derive(Clone, Debug, Serialize)]
pub struct Scene {
    pub id: Id,
    pub start: usize,
    pub end: usize,
    pub number: String,
    pub heading: String,
    pub synopsis: String,
    pub color: Color,
    pub omitted: bool,
    pub characters: Vec<String>,
    pub word_count: usize,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct CharacterStats {
    pub cues: usize,
    pub dialogue_words: usize,
    pub scenes: usize,
}

impl Document {
    /// Rebuild the screenplay-specific dictionary from all paragraph text.
    pub fn rebuild_script_dictionary(&mut self) {
        let mut counts = BTreeMap::<String, usize>::new();
        for paragraph in &self.paragraphs {
            let mut word = String::new();
            for ch in paragraph.text.chars().chain(std::iter::once(' ')) {
                if ch.is_alphabetic() {
                    word.extend(ch.to_lowercase());
                } else if word.chars().count() >= 4 {
                    *counts.entry(std::mem::take(&mut word)).or_default() += 1;
                } else {
                    word.clear();
                }
            }
        }
        self.script_dictionary = counts
            .into_iter()
            .filter_map(|(word, count)| (count > 1).then_some(word))
            .collect();
    }

    pub fn allocate_id(&mut self) -> Result<Id, Error> {
        let id = self.next_id;
        self.next_id = id
            .checked_add(1)
            .ok_or_else(|| Error("Identifier limit reached".into()))?;
        Ok(id)
    }
    pub fn paragraph(&self, id: Id) -> Option<&Paragraph> {
        self.paragraphs.iter().find(|p| p.id == id)
    }
    pub fn index(&self, id: Id) -> Option<usize> {
        self.paragraphs.iter().position(|p| p.id == id)
    }
    pub fn validate(&self) -> Result<(), Error> {
        if (self.kind == DocumentKind::Storyboard) != self.storyboard.is_some() {
            return Err(Error(
                "Storyboard documents must contain storyboard data".into(),
            ));
        }
        if (self.kind == DocumentKind::PitchDeck) != self.pitch_deck.is_some() {
            return Err(Error(
                "Pitch deck documents must contain pitch deck data".into(),
            ));
        }
        if let Some(storyboard) = &self.storyboard {
            storyboard.validate()?;
        }
        if let Some(pitch_deck) = &self.pitch_deck {
            pitch_deck.validate()?;
        }
        self.validate_revisions()?;
        self.validate_elements()?;
        self.smart_types.validate()?;
        if self.character_genders.len() > MAX_PARAGRAPHS
            || self.character_genders.keys().any(|name| {
                name.is_empty()
                    || name.len() > 512 * 1024
                    || name.contains(['\n', '\r', '\0'])
                    || *name != character_name(name)
            })
        {
            return Err(Error("Invalid character gender assignments".into()));
        }
        for field in TitleField::ALL {
            let text = self.title_page.text(field);
            if text.len() > 8192 || text.contains('\0') {
                return Err(Error(
                    "Title-page text is too long or contains a null character".into(),
                ));
            }
        }
        if let Some(image) = &self.title_page.image
            && !image.valid_header()
        {
            return Err(Error(
                "Title-page images must be PNG files up to 1 MiB or SVG files up to 8 MiB".into(),
            ));
        }
        if let Some(source) = &self.fdx_source {
            let mut ids = HashSet::with_capacity(source.paragraph_ids.len());
            if source.paragraph_ids.len() > MAX_PARAGRAPHS
                || source
                    .paragraph_ids
                    .iter()
                    .any(|id| *id == 0 || *id >= self.next_id || !ids.insert(*id))
            {
                return Err(Error("Invalid FDX paragraph bindings".into()));
            }
        }
        if self.fountain.boneyard.len() > MAX_PARAGRAPHS
            || self.fountain.extra_title_fields.len() > MAX_PARAGRAPHS
            || self
                .fountain
                .boneyard
                .iter()
                .any(|comment| comment.text.contains('\0'))
            || self.fountain.extra_title_fields.iter().any(|(key, value)| {
                key.is_empty() || key.contains(['\0', '\n', '\r', ':']) || value.contains('\0')
            })
        {
            return Err(Error("Invalid Fountain metadata".into()));
        }
        if self.paragraphs.is_empty() || self.paragraphs.len() > MAX_PARAGRAPHS {
            return Err(Error("Document must contain 1–50,000 elements".into()));
        }
        if self.notes.len() > MAX_PARAGRAPHS
            || self.beats.len() > MAX_PARAGRAPHS
            || self.storage_bins.len() > MAX_PARAGRAPHS
            || self.revisions.len() > 1000
        {
            return Err(Error("Too many notes, beats, or revision sets".into()));
        }
        let total_ids = self.paragraphs.len()
            + self.notes.len()
            + self.beats.len()
            + self.revisions.len()
            + self.tags.len()
            + self.versions.len()
            + self.storage_bins.len();
        let mut ids = HashSet::with_capacity(total_ids);
        for id in self
            .paragraphs
            .iter()
            .map(|p| p.id)
            .chain(self.notes.iter().map(|n| n.id))
            .chain(self.beats.iter().map(|b| b.id))
            .chain(self.revisions.iter().map(|r| r.id))
            .chain(self.tags.iter().map(|t| t.id))
            .chain(self.versions.iter().map(|v| v.id))
            .chain(self.storage_bins.iter().map(|bin| bin.id))
        {
            if id == 0 || !ids.insert(id) || id >= self.next_id {
                return Err(Error("Invalid or duplicate document identifier".into()));
            }
        }
        let mut stored_blocks = 0;
        for bin in &self.storage_bins {
            stored_blocks += bin.blocks.len();
            if (bin.kind == StorageBinKind::Snippet && bin.blocks.is_empty())
                || (bin.kind != StorageBinKind::Snippet && !bin.blocks.is_empty())
                || stored_blocks > MAX_PARAGRAPHS
            {
                return Err(Error("Invalid number of Storage Bin blocks".into()));
            }
            if bin.note.len() > 512 * 1024
                || bin.note.contains('\0')
                || bin.todos.len() > MAX_PARAGRAPHS
                || bin.todos.iter().any(|item| {
                    item.text.is_empty() || item.text.len() > 4096 || item.text.contains('\0')
                })
            {
                return Err(Error("Invalid Storage Bin note or checklist".into()));
            }
            for block in bin.blocks.iter() {
                let len = block.text.chars().count();
                let mut end = 0;
                if block.text.len() > 512 * 1024 || block.text.contains('\0') {
                    return Err(Error("Invalid Storage Bin text".into()));
                }
                for range in &block.style_ranges {
                    if range.start < end || range.start >= range.end || range.end > len {
                        return Err(Error("Invalid Storage Bin text style range".into()));
                    }
                    end = range.end;
                }
            }
        }
        for p in &self.paragraphs {
            if p.text.len() > 512 * 1024 || p.text.contains('\0') {
                return Err(Error(
                    "Element text is too long or contains a null character".into(),
                ));
            }
            if !p.style_ranges.is_empty() {
                let len = p.text.chars().count();
                let mut end = 0;
                for range in &p.style_ranges {
                    if range.start < end || range.start >= range.end || range.end > len {
                        return Err(Error("Invalid text style range".into()));
                    }
                    end = range.end;
                }
            }
            if let Some(alternatives) = &p.alternate_dialogue {
                if !self.kind.is_screenplay()
                    || p.kind != Element::Dialogue
                    || alternatives.variants.len() < 2
                    || alternatives.selected >= alternatives.variants.len()
                {
                    return Err(Error("Invalid alternate dialogue set".into()));
                }
                for variant in &alternatives.variants {
                    if variant.text.len() > 512 * 1024 || variant.text.contains('\0') {
                        return Err(Error(
                            "Alternate dialogue is too long or contains a null character".into(),
                        ));
                    }
                    let len = variant.text.chars().count();
                    let mut end = 0;
                    for range in &variant.style_ranges {
                        if range.start < end || range.start >= range.end || range.end > len {
                            return Err(Error("Invalid alternate dialogue style range".into()));
                        }
                        end = range.end;
                    }
                    if variant.revision_ranges.iter().any(|range| {
                        range.start >= range.end
                            || range.end > len
                            || !self
                                .revisions
                                .iter()
                                .any(|revision| revision.id == range.revision)
                    }) || variant.deletion_marks.iter().any(|mark| {
                        mark.offset > len
                            || !self
                                .revisions
                                .iter()
                                .any(|revision| revision.id == mark.revision)
                    }) {
                        return Err(Error("Invalid alternate dialogue revision marks".into()));
                    }
                }
            }
            if p.format_override.as_ref().is_some_and(|format| {
                format
                    .spacing_hundredths
                    .is_some_and(|v| !(50..=300).contains(&v))
                    || format
                        .space_before_centi_points
                        .is_some_and(|v| v.unsigned_abs() > 21_600)
                    || [
                        format.first_indent_milli_inches,
                        format.left_indent_milli_inches,
                        format.right_indent_milli_inches,
                    ]
                    .into_iter()
                    .flatten()
                    .any(|v| v.unsigned_abs() > 85_000)
            }) {
                return Err(Error("Invalid paragraph formatting override".into()));
            }
            if let Some(r) = p.revision
                && !self.revisions.iter().any(|v| v.id == r)
            {
                return Err(Error("Element references a missing revision set".into()));
            }
            if p.subtitle_timing
                .is_some_and(|timing| timing.end_ms <= timing.start_ms)
            {
                return Err(Error(
                    "Subtitle cue end time must follow its start time".into(),
                ));
            }
        }
        if self
            .notes
            .iter()
            .any(|n| self.paragraph(n.paragraph).is_none())
        {
            return Err(Error("Note references a missing element".into()));
        }
        for b in &self.beats {
            if !b.x.is_finite()
                || !b.y.is_finite()
                || b.x.abs() > 100_000.0
                || b.y.abs() > 100_000.0
            {
                return Err(Error("Invalid beat position".into()));
            }
            if let Some(id) = b.scene
                && !self
                    .paragraph(id)
                    .is_some_and(|p| p.kind == Element::SceneHeading)
            {
                return Err(Error("Beat references a missing scene".into()));
            }
        }
        if let Some(r) = self.active_revision
            && !self.revisions.iter().any(|v| v.id == r)
        {
            return Err(Error("Active revision set is missing".into()));
        }
        if self.estimated_bytes() > MAX_FILE_BYTES {
            return Err(Error("Document exceeds 16 MiB limit".into()));
        }
        if self.tags.len() > MAX_PARAGRAPHS
            || self.schedule.len() > MAX_PARAGRAPHS
            || self.versions.len() > MAX_SAVED_VERSIONS
        {
            return Err(Error(
                "Too many tags, schedule entries, or saved versions".into(),
            ));
        }
        for t in &self.tags {
            if self.paragraph(t.paragraph).is_none()
                || t.category.trim().is_empty()
                || t.item.trim().is_empty()
            {
                return Err(Error("Invalid production tag".into()));
            }
        }
        for (id, mapping) in &self.scene_mappings {
            let scene_plan_text = [
                &mapping.intention,
                &mapping.obstacle,
                &mapping.reaction,
                &mapping.three_act.act_one.entry,
                &mapping.three_act.act_one.first_move,
                &mapping.three_act.act_one.turn,
                &mapping.three_act.act_two.tactic,
                &mapping.three_act.act_two.complication,
                &mapping.three_act.act_two.turn,
                &mapping.three_act.act_three.climax,
                &mapping.three_act.act_three.outcome,
                &mapping.three_act.act_three.exit_state,
            ];
            if !self
                .paragraph(*id)
                .is_some_and(|p| p.kind == Element::SceneHeading)
                || scene_plan_text
                    .iter()
                    .any(|text| text.len() > 64 * 1024 || text.contains('\0'))
                || mapping.position.is_some_and(|position| {
                    position.iter().any(|coordinate| {
                        !coordinate.is_finite() || !(0.0..=99_000.0).contains(coordinate)
                    })
                })
            {
                return Err(Error("Invalid scene mapping".into()));
            }
        }
        if self.story_embryo.as_ref().is_some_and(|embryo| {
            !embryo.is_complete()
                || embryo
                    .plot_points()
                    .iter()
                    .any(|(_, point)| point.len() > 64 * 1024 || point.contains('\0'))
        }) {
            return Err(Error("Invalid or incomplete story embryo".into()));
        }
        for (id, meta) in &self.production {
            if !self
                .paragraph(*id)
                .is_some_and(|p| p.kind == Element::SceneHeading)
                || meta.running_seconds > 86400
                || meta.story_day > 100000
            {
                return Err(Error("Invalid scene production properties".into()));
            }
        }
        for row in &self.schedule {
            match row {
                ScheduleEntry::Scene {
                    scene,
                    day,
                    minutes,
                } => {
                    if !self
                        .paragraph(*scene)
                        .is_some_and(|p| p.kind == Element::SceneHeading)
                        || *day > 100000
                        || *minutes > 1440
                    {
                        return Err(Error("Invalid scheduled scene".into()));
                    }
                }
                ScheduleEntry::Break { day, minutes, .. } => {
                    if *day > 100000 || *minutes > 1440 {
                        return Err(Error("Invalid schedule break".into()));
                    }
                }
            }
        }
        Ok(())
    }
    pub fn estimated_bytes(&self) -> usize {
        self.storyboard
            .as_ref()
            .map_or(0, Storyboard::estimated_bytes)
            + self
                .pitch_deck
                .as_ref()
                .map_or(0, PitchDeck::estimated_bytes)
            + self
                .script_dictionary
                .iter()
                .map(|word| word.len() + 24)
                .sum::<usize>()
            + self
                .writer_preferences
                .personal_dictionary
                .iter()
                .chain(&self.writer_preferences.ignored_words)
                .map(|word| word.len() + 24)
                .sum::<usize>()
            + self
                .writer_preferences
                .autocorrect_replacements
                .iter()
                .map(|r| r.shortcut.len() + r.replacement.len() + 48)
                .sum::<usize>()
            + self.header_footer.header.len()
            + self.header_footer.footer.len()
            + self.more_continues.dialogue_more_text.len()
            + self.more_continues.dialogue_continued_text.len()
            + self.more_continues.scene_bottom_text.len()
            + self.more_continues.scene_top_text.len()
            + self.more_continues.font_family.len()
            + self.story_embryo.as_ref().map_or(0, |embryo| {
                embryo
                    .plot_points()
                    .iter()
                    .map(|(_, point)| point.len())
                    .sum::<usize>()
                    + 128
            })
            + self
                .scene_mappings
                .values()
                .map(|mapping| {
                    mapping.intention.len()
                        + mapping.obstacle.len()
                        + mapping.reaction.len()
                        + mapping.three_act.act_one.entry.len()
                        + mapping.three_act.act_one.first_move.len()
                        + mapping.three_act.act_one.turn.len()
                        + mapping.three_act.act_two.tactic.len()
                        + mapping.three_act.act_two.complication.len()
                        + mapping.three_act.act_two.turn.len()
                        + mapping.three_act.act_three.climax.len()
                        + mapping.three_act.act_three.outcome.len()
                        + mapping.three_act.act_three.exit_state.len()
                        + 128
                })
                .sum::<usize>()
            + self.smart_types.estimated_bytes()
            + self
                .fountain
                .extra_title_fields
                .iter()
                .map(|(key, value)| key.len() + value.len() + 48)
                .sum::<usize>()
            + self
                .fountain
                .boneyard
                .iter()
                .map(|comment| comment.text.len() + 32)
                .sum::<usize>()
            + self
                .element_definitions
                .iter()
                .map(|d| d.name.len() + d.next_element.len() + 160)
                .sum::<usize>()
            + self
                .fdx_source
                .as_ref()
                .map_or(0, |s| s.xml.len() + s.paragraph_ids.len() * 8)
            + self
                .highland_source
                .as_ref()
                .map_or(0, |source| source.len())
            + self
                .storage_bins
                .iter()
                .flat_map(|bin| bin.blocks.iter())
                .map(|block| {
                    block.text.len()
                        + block.definition.as_ref().map_or(0, String::len)
                        + block.style_ranges.len() * std::mem::size_of::<TextStyleRange>()
                        + 128
                })
                .sum::<usize>()
            + self
                .paragraphs
                .iter()
                .map(|p| {
                    p.text.len()
                        + p.alternate_dialogue.as_ref().map_or(0, |alternatives| {
                            alternatives
                                .variants
                                .iter()
                                .map(|variant| {
                                    variant.text.len()
                                        + variant.style_ranges.len()
                                            * std::mem::size_of::<TextStyleRange>()
                                        + variant.revision_ranges.len() * 32
                                        + variant.deletion_marks.len() * 24
                                })
                                .sum::<usize>()
                                + alternatives.variants.len() * 64
                        })
                        + p.definition.as_ref().map_or(0, String::len)
                        + p.synopsis.len()
                        + p.revision_ranges.len() * 32
                        + p.style_ranges.len() * std::mem::size_of::<TextStyleRange>()
                        + p.deletion_marks.len() * 24
                        + p.scene_number.as_ref().map_or(0, String::len)
                        + 160
                })
                .sum::<usize>()
            + self
                .locked_pages
                .iter()
                .map(|p| p.label.len() + 64)
                .sum::<usize>()
            + self.notes.iter().map(|n| n.text.len() + 64).sum::<usize>()
            + self
                .beats
                .iter()
                .map(|b| b.title.len() + b.body.len() + 96)
                .sum::<usize>()
            + self
                .revisions
                .iter()
                .map(|r| r.name.len() + r.date.len() + r.mark.len() + 64)
                .sum::<usize>()
            + self.title_page.title.len()
            + self
                .character_genders
                .keys()
                .map(|name| name.len() + 32)
                .sum::<usize>()
            + self.title_page.author.len()
            + self.title_page.credit.len()
            + self.title_page.source.len()
            + self.title_page.draft_date.len()
            + self.title_page.contact.len()
            + self.title_page.formats.len() * 64
            + self
                .title_page
                .image
                .as_ref()
                .map_or(0, |image| image.storage_len())
            + self
                .tags
                .iter()
                .map(|t| t.category.len() + t.item.len() + 64)
                .sum::<usize>()
            + self
                .production
                .values()
                .map(|p| {
                    p.time_of_day.len()
                        + p.story_date.len()
                        + p.extras.len()
                        + p.notes.len()
                        + p.budget.len()
                        + p.act.len()
                        + 128
                })
                .sum::<usize>()
            + self
                .schedule
                .iter()
                .map(|r| match r {
                    ScheduleEntry::Scene { .. } => 64,
                    ScheduleEntry::Break { label, .. } => label.len() + 64,
                })
                .sum::<usize>()
            + self
                .versions
                .iter()
                .map(|v| v.name.len() + v.snapshot.len() + 64)
                .sum::<usize>()
    }
    pub fn word_count(&self) -> usize {
        self.paragraphs
            .iter()
            .filter(|p| p.kind.is_printed())
            .map(|p| p.text.split_whitespace().count())
            .sum()
    }
    pub fn scenes(&self) -> Vec<Scene> {
        self.collect_scenes(false)
    }
    /// Returns scene heading IDs and their sequential/assigned numbers without scanning scene bodies.
    pub fn scene_numbers(&self) -> BTreeMap<Id, String> {
        let mut numbers = BTreeMap::new();
        let mut n = 1;
        for p in &self.paragraphs {
            if p.kind == Element::SceneHeading && !p.text.trim().is_empty() {
                let num = p.scene_number.clone().unwrap_or_else(|| n.to_string());
                numbers.insert(p.id, num);
                n += 1;
            }
        }
        numbers
    }
    /// Collects unique character names in lowercase in a single pass without stats calculations.
    pub fn character_names_lowercase(&self) -> HashSet<String> {
        let mut result = HashSet::new();
        for p in &self.paragraphs {
            if p.kind == Element::Character {
                let name = character_name(&p.text);
                if !name.is_empty() {
                    result.insert(name.to_lowercase());
                }
            }
        }
        result
    }
    /// Includes unfinished scene headings so a new index card remains editable.
    pub fn index_cards(&self) -> Vec<Scene> {
        self.collect_scenes(true)
    }
    fn collect_scenes(&self, include_empty: bool) -> Vec<Scene> {
        let headings: Vec<usize> = self
            .paragraphs
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                (p.kind == Element::SceneHeading && (include_empty || !p.text.trim().is_empty()))
                    .then_some(i)
            })
            .collect();
        headings
            .iter()
            .enumerate()
            .filter_map(|(n, start)| {
                let p = self.paragraphs.get(*start)?;
                let end = headings
                    .get(n + 1)
                    .copied()
                    .unwrap_or(self.paragraphs.len());
                let body = self.paragraphs.get(*start..end)?;
                let characters: BTreeSet<String> = body
                    .iter()
                    .filter(|p| p.kind == Element::Character)
                    .map(|p| character_name(&p.text))
                    .filter(|s| !s.is_empty())
                    .collect();
                Some(Scene {
                    id: p.id,
                    start: *start,
                    end,
                    number: p
                        .scene_number
                        .clone()
                        .unwrap_or_else(|| (n + 1).to_string()),
                    heading: emphasis::plain_text(&p.display_text()),
                    synopsis: p.synopsis.clone(),
                    color: p.color,
                    omitted: p.omitted,
                    characters: characters.into_iter().collect(),
                    word_count: body.iter().map(|p| p.text.split_whitespace().count()).sum(),
                })
            })
            .collect()
    }
    pub fn characters(&self) -> BTreeMap<String, CharacterStats> {
        let mut result: BTreeMap<String, CharacterStats> = BTreeMap::new();
        let mut speaker = String::new();
        let mut in_scene = false;
        let mut scene_characters = HashSet::new();
        for p in &self.paragraphs {
            // Empty headings belong to the preceding scene, as in collect_scenes(false).
            if p.kind == Element::SceneHeading && !p.text.trim().is_empty() {
                in_scene = true;
                scene_characters.clear();
            }
            match p.kind {
                Element::Character => {
                    speaker = character_name(&p.text);
                    let stats = result.entry(speaker.clone()).or_default();
                    stats.cues += 1;
                    if in_scene && !speaker.is_empty() && scene_characters.insert(speaker.clone()) {
                        stats.scenes += 1;
                    }
                }
                Element::Dialogue => {
                    if !speaker.is_empty() {
                        result.entry(speaker.clone()).or_default().dialogue_words +=
                            p.text.split_whitespace().count();
                    }
                }
                Element::Parenthetical => {}
                _ => speaker.clear(),
            }
        }
        result
    }
}

pub fn character_name(text: &str) -> String {
    let text = emphasis::plain_text(text);
    text.split('(')
        .next()
        .unwrap_or(&text)
        .trim()
        .to_uppercase()
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn legacy_cousine_preference_loads_and_saves_as_scrupulous_mono() {
        let preferences: WriterPreferences =
            serde_json::from_str(r#"{"screenplay_font":"Cousine","sentence_spacing":2}"#).unwrap();

        assert_eq!(
            preferences.screenplay_font,
            ScreenplayFont::ScrupulousScreenplay
        );
        assert_eq!(preferences.novel_font, NovelFont::ScrupulousNovel);
        assert_eq!(preferences.sentence_spacing, 2);
        assert_eq!(
            serde_json::to_value(preferences).unwrap()["screenplay_font"],
            "ScrupulousMono"
        );
    }

    #[test]
    fn legacy_sans_preference_loads_and_saves_as_scrupulous_sans() {
        let preferences: WriterPreferences =
            serde_json::from_str(r#"{"screenplay_font":"CourierPrimeSans"}"#).unwrap();

        assert_eq!(
            preferences.screenplay_font,
            ScreenplayFont::ScrupulousScreenplaySans
        );
        assert_eq!(
            serde_json::to_value(preferences).unwrap()["screenplay_font"],
            "ScrupulousSans"
        );
    }

    #[test]
    fn novel_display_font_round_trips_with_document_preferences() {
        let mut document = Document::new_novel();
        document.writer_preferences.novel_font = NovelFont::ScrupulousNovelSans;
        let encoded = serde_json::to_vec(&document).unwrap();
        let restored: Document = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(
            restored.writer_preferences.novel_font,
            NovelFont::ScrupulousNovelSans
        );
    }

    #[test]
    fn variable_display_weights_default_validate_and_round_trip() {
        let defaults: WriterPreferences = serde_json::from_str("{}").unwrap();
        assert_eq!(defaults.novel_font_weights, DisplayFontWeights::DEFAULT);
        assert_eq!(
            defaults.screenplay_font_weights,
            DisplayFontWeights::DEFAULT
        );

        let mut preferences = WriterPreferences {
            novel_font_weights: DisplayFontWeights {
                regular: 475,
                bold: 650,
            },
            screenplay_font_weights: DisplayFontWeights {
                regular: 550,
                bold: 600,
            },
            ..defaults
        };
        assert!(preferences.valid());
        let encoded = serde_json::to_vec(&preferences).unwrap();
        assert_eq!(
            serde_json::from_slice::<WriterPreferences>(&encoded).unwrap(),
            preferences
        );
        preferences.novel_font_weights.regular = 575;
        preferences.screenplay_font_weights.bold = 601;
        assert!(!preferences.valid());
        assert_eq!(preferences.novel_font_weights.weight(false), 550);
        assert_eq!(preferences.screenplay_font_weights.weight(true), 600);
    }

    #[test]
    fn text_edits_preserve_unicode_revision_ranges_and_locked_offsets() {
        for (old, new) in [
            ("", "ß👩🏽‍🚀"),
            ("aé👩🏽‍🚀 z", "aé新👩🏽‍🚀 z"),
            ("repeat repeat", "repeat"),
            ("éé", "é"),
            ("same", "same"),
            ("prefix and suffix", "prefix middle suffix"),
            ("remove everything", ""),
        ] {
            for recording in [false, true] {
                let mut actual = Document::default();
                actual.standard_revision_sets().unwrap();
                actual.revision_settings.enabled = recording;
                actual.paragraphs[0].text = old.into();
                let len = old.chars().count();
                if len > 0 {
                    actual.paragraphs[0].revision_ranges.push(RevisionRange {
                        start: 0,
                        end: len,
                        revision: actual.revisions[1].id,
                    });
                }
                actual.locked_pages = [0, len / 2, len]
                    .into_iter()
                    .enumerate()
                    .map(|(i, offset)| LockedPage {
                        paragraph: 1,
                        offset,
                        label: (i + 1).to_string(),
                        level: 0,
                    })
                    .collect();
                let mut expected = actual.clone();
                let before: Vec<_> = old.chars().collect();
                let after: Vec<_> = new.chars().collect();
                if before != after {
                    let start = before
                        .iter()
                        .zip(&after)
                        .take_while(|(a, b)| a == b)
                        .count();
                    let suffix = before[start..]
                        .iter()
                        .rev()
                        .zip(after[start..].iter().rev())
                        .take_while(|(a, b)| a == b)
                        .count();
                    let end = before.len() - suffix;
                    let inserted = after.len() - start - suffix;
                    let revision = expected.recording_revision();
                    expected.paragraphs[0].edit_annotation(start, end, inserted, revision);
                    expected.paragraphs[0].text = new.into();
                    for lock in &mut expected.locked_pages {
                        lock.offset = transform_offset(lock.offset, start, end, inserted);
                    }
                }
                actual.edit_text(1, new.into()).unwrap();
                assert_eq!(
                    actual, expected,
                    "{old:?} -> {new:?}, recording={recording}"
                );
            }
        }
    }

    #[test]
    fn identifiers_are_checked() {
        let mut d = Document::default();
        d.paragraphs.push(Paragraph::default());
        assert!(d.validate().is_err());
        d.paragraphs.pop();
        d.next_id = u64::MAX;
        assert!(d.allocate_id().is_err());
    }
    #[test]
    fn scene_and_character_reports() {
        let mut d = Document::default();
        d.paragraphs = vec![
            Paragraph::new(1, Element::SceneHeading, "INT. LAB - DAY"),
            Paragraph::new(2, Element::Character, "ALEX (V.O.)"),
            Paragraph::new(3, Element::Dialogue, "Hello, world."),
        ];
        d.next_id = 4;
        d.validate().unwrap();
        assert_eq!(d.scenes()[0].characters, vec!["ALEX"]);
        assert_eq!(d.characters()["ALEX"].dialogue_words, 2);
    }
}
