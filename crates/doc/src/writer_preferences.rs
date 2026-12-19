use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutocorrectReplacement {
    pub shortcut: String,
    pub replacement: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProofreadingTimer {
    #[default]
    Immediately,
    AfterPause,
    ManualReview,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScreenplayFont {
    #[default]
    #[serde(rename = "ScrupulousMono", alias = "CourierPrime", alias = "Cousine")]
    ScrupulousScreenplay,
    #[serde(rename = "ScrupulousSans", alias = "CourierPrimeSans")]
    ScrupulousScreenplaySans,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NovelFont {
    #[default]
    ScrupulousNovel,
    ScrupulousNovelSans,
    ScrupulousAcademic,
}

impl NovelFont {
    pub const fn family_name(self) -> &'static str {
        match self {
            Self::ScrupulousNovel => "Scrupulous Novel",
            Self::ScrupulousNovelSans => "Scrupulous Novel Sans",
            Self::ScrupulousAcademic => "Scrupulous Academic",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplayFontWeights {
    pub regular: u16,
    pub bold: u16,
}

impl DisplayFontWeights {
    pub const DEFAULT: Self = Self {
        regular: 400,
        bold: 700,
    };
    pub const STEP: u16 = 25;

    pub const fn range(bold: bool) -> std::ops::RangeInclusive<u16> {
        if bold { 600..=700 } else { 400..=550 }
    }

    pub fn weight(self, bold: bool) -> u16 {
        let value = if bold { self.bold } else { self.regular };
        let range = Self::range(bold);
        let bounded = value.clamp(*range.start(), *range.end());
        (bounded + Self::STEP / 2) / Self::STEP * Self::STEP
    }

    fn valid(self) -> bool {
        self.regular == self.weight(false) && self.bold == self.weight(true)
    }
}

impl Default for DisplayFontWeights {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DefaultSaveFormat {
    /// Save the complete Scrupulous workspace by default.
    #[default]
    #[serde(rename = "ScriptCraftProject")]
    ScrupulousStudioProject,
    /// Save the active screenplay as a Final Draft document by default.
    FinalDraft,
    /// Save the active screenplay as Open Screenplay Format XML by default.
    OpenScreenplay,
}

impl DefaultSaveFormat {
    pub const fn label(self) -> &'static str {
        match self {
            Self::ScrupulousStudioProject => "Scrupulous Project (.scrupulous-project)",
            Self::FinalDraft => "Final Draft (.fdx)",
            Self::OpenScreenplay => "Open Screenwriting Format (.xml)",
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::ScrupulousStudioProject => "scrupulous-project",
            Self::FinalDraft => "fdx",
            Self::OpenScreenplay => "xml",
        }
    }

    pub const fn requires_compatibility_warning(self) -> bool {
        !matches!(self, Self::ScrupulousStudioProject)
    }
}

impl ScreenplayFont {
    pub const fn family_name(self) -> &'static str {
        match self {
            Self::ScrupulousScreenplay => "Scrupulous Screenplay",
            Self::ScrupulousScreenplaySans => "Scrupulous Screenplay Sans",
        }
    }
}

/// Completion source used in screenplay prose and elements.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScreenplayCompletionMode {
    Words,
    #[default]
    Contextual,
    Both,
}

/// Writing and display preferences stored with each document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WriterPreferences {
    pub markup: crate::markup::MarkupPreferences,
    /// Default Save target for a new workspace and screenplay Save As choice.
    pub default_save_format: DefaultSaveFormat,
    /// Editor typeface for Screenplay and Multi-Cam Sitcom modes.
    pub screenplay_font: ScreenplayFont,
    /// Editor typeface for novels.
    pub novel_font: NovelFont,
    /// Editor typeface for Academic Writing documents.
    pub academic_font: NovelFont,
    /// Editor weights for Screenplay and Multi-Cam Sitcom modes.
    pub screenplay_font_weights: DisplayFontWeights,
    /// Editor weights for novels.
    pub novel_font_weights: DisplayFontWeights,
    /// Editor weights for Academic Writing documents.
    pub academic_font_weights: DisplayFontWeights,
    /// Number of spaces inserted after sentence punctuation when typing.
    pub sentence_spacing: u8,
    pub bold_scene_headings: bool,
    pub underline_scene_headings: bool,
    /// Number of screenplay lines before a scene heading.
    pub scene_heading_spacing: u8,
    pub automatic_character_continued: bool,
    /// Enable controls for alternate takes of dialogue.
    pub alternative_dialogue: bool,
    /// Restore the last text insertion point when this document is opened.
    pub save_cursor_position: bool,
    /// Look for likely screenplay formatting mistakes before opening PDF export.
    pub scan_format_errors_before_printing: bool,
    /// Open format-specific export settings before choosing a save destination.
    pub show_export_options_before_saving: bool,
    /// Inspect unknown file extensions for recognizable supported document structures.
    pub adaptive_document_extension: bool,
    pub spell_checking: bool,
    pub grammar_checking: bool,
    pub proofreading_timer: ProofreadingTimer,
    pub proofread_punctuation: bool,
    pub proofread_formatting: bool,
    pub proofread_grammar: bool,
    pub proofread_word_choice: bool,
    /// Flag contractions in screenplay Action elements.
    pub avoid_contractions_in_action: bool,
    pub autocorrect: bool,
    /// Add missing apostrophes to common contractions while typing.
    pub autocorrect_apostrophe_fixes: bool,
    /// Correct a curated list of common spelling typos while typing.
    pub autocorrect_common_typos: bool,
    pub autocapitalize_first_word: bool,
    pub autocorrect_double_capitals: bool,
    pub smart_quotes: bool,
    /// Convert dashes to the convention for the document kind while typing.
    pub convert_dashes: bool,
    /// Convert ellipses to the convention for the document kind while typing.
    pub convert_ellipses: bool,
    pub smart_selection: bool,
    /// Suggest dictionary and repeated prose words while typing.
    pub word_completion_suggestions: bool,
    /// Select word or element-specific contextual suggestions in screenplays.
    pub screenplay_completion_mode: ScreenplayCompletionMode,
    /// Include Moby name spellings in word completion suggestions.
    pub completion_names: bool,
    /// Include Moby place spellings in word completion suggestions.
    pub completion_places: bool,
    /// Include Moby acronym spellings in word completion suggestions.
    pub completion_acronyms: bool,
    /// Include ScrupulousWordsStandard in word completion suggestions.
    pub modern_language: bool,
    /// Include the uncensored word list in word completion suggestions.
    pub uncensored_words: bool,
    /// Include the experimental English Wiktionary list in word suggestions.
    pub wiktionary_words: bool,
    pub format_scene_headings: bool,
    pub auto_pair_parentheses: bool,
    pub auto_pair_brackets: bool,
    pub auto_pair_quotes: bool,
    pub ignore_uppercase_words: bool,
    pub ignore_words_with_numbers: bool,
    pub flag_repeated_words: bool,
    /// Words accepted by spellcheck in this document.
    pub personal_dictionary: Vec<String>,
    /// Words ignored by spellcheck in this document.
    pub ignored_words: Vec<String>,
    pub auto_format_transitions: bool,
    pub auto_format_shot_headings: bool,
    pub auto_format_character_cues: bool,
    pub autocorrect_replacements: Vec<AutocorrectReplacement>,
}

impl Default for WriterPreferences {
    fn default() -> Self {
        Self {
            markup: Default::default(),
            default_save_format: DefaultSaveFormat::default(),
            screenplay_font: ScreenplayFont::default(),
            novel_font: NovelFont::default(),
            academic_font: NovelFont::ScrupulousAcademic,
            screenplay_font_weights: DisplayFontWeights::DEFAULT,
            novel_font_weights: DisplayFontWeights::DEFAULT,
            academic_font_weights: DisplayFontWeights::DEFAULT,
            sentence_spacing: 1,
            bold_scene_headings: true,
            underline_scene_headings: false,
            scene_heading_spacing: 2,
            automatic_character_continued: true,
            alternative_dialogue: false,
            save_cursor_position: true,
            scan_format_errors_before_printing: true,
            show_export_options_before_saving: false,
            adaptive_document_extension: false,
            spell_checking: true,
            grammar_checking: true,
            proofreading_timer: ProofreadingTimer::default(),
            proofread_punctuation: true,
            proofread_formatting: true,
            proofread_grammar: true,
            proofread_word_choice: true,
            avoid_contractions_in_action: false,
            autocorrect: true,
            autocorrect_apostrophe_fixes: true,
            autocorrect_common_typos: true,
            autocapitalize_first_word: true,
            autocorrect_double_capitals: true,
            smart_quotes: true,
            convert_dashes: true,
            convert_ellipses: true,
            smart_selection: true,
            word_completion_suggestions: true,
            screenplay_completion_mode: ScreenplayCompletionMode::default(),
            completion_names: true,
            completion_places: true,
            completion_acronyms: true,
            modern_language: true,
            uncensored_words: false,
            wiktionary_words: false,
            format_scene_headings: true,
            auto_pair_parentheses: true,
            auto_pair_brackets: true,
            auto_pair_quotes: true,
            ignore_uppercase_words: true,
            ignore_words_with_numbers: true,
            flag_repeated_words: true,
            personal_dictionary: Vec::new(),
            ignored_words: Vec::new(),
            auto_format_transitions: true,
            auto_format_shot_headings: true,
            auto_format_character_cues: true,
            autocorrect_replacements: Vec::new(),
        }
    }
}

impl WriterPreferences {
    pub fn valid(&self) -> bool {
        self.screenplay_font_weights.valid()
            && self.novel_font_weights.valid()
            && self.academic_font_weights.valid()
            && (1..=2).contains(&self.sentence_spacing)
            && (1..=2).contains(&self.scene_heading_spacing)
            && self.autocorrect_replacements.len() <= 40
            && self.autocorrect_replacements.iter().all(|replacement| {
                replacement.shortcut.chars().count() <= 64
                    && replacement.replacement.chars().count() <= 128
            })
            && self.personal_dictionary.len() <= 500
            && self.ignored_words.len() <= 500
            && self
                .personal_dictionary
                .iter()
                .chain(&self.ignored_words)
                .all(|word| {
                    !word.is_empty()
                        && word.chars().count() <= 64
                        && word.chars().any(char::is_alphanumeric)
                        && word.chars().all(|c| !c.is_whitespace() && !c.is_control())
                })
    }
}
