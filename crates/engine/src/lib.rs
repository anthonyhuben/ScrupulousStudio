//! UI-independent editing session.
pub mod backup;
mod clipboard;
pub mod diff;
pub mod gender;
pub mod io;
pub mod library;
mod pitch_deck;
pub mod production;
mod production_edit;
pub mod rename;
pub mod sample;
pub mod scene_draft;
pub mod smart_types;
mod storage_bins;
mod storyboard;
pub mod transcription_library;
pub use diff::{
    DiffFilter, DraftDiff, ParagraphDiff, ParagraphDiffKind, compare_documents,
    compare_version_with_document, compare_versions, current_timestamp, format_timestamp,
};
pub use pitch_deck::PitchDeckEdit;
pub use scene_draft::{SceneDraftEdit, SceneDraftFormat};
pub use scrupulous_studio_analysis::{appearances, character_report};
use scrupulous_studio_doc::{
    Beat, Color, Document, Element, Id, MAX_FILE_BYTES, Note, Paper, Paragraph, Revision,
    SavedCursorPosition, ScheduleEntry, TitlePage,
};
use scrupulous_studio_layout::{Layout, PaginationCache, paginate};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
pub use storage_bins::StorageBinEdit;
pub use storyboard::StoryboardEdit;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Document(#[from] scrupulous_studio_doc::Error),
    #[error(transparent)]
    Format(#[from] scrupulous_switcher::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    EditStorageBins {
        edit: StorageBinEdit,
    },
    EditStoryboard {
        edit: StoryboardEdit,
    },
    EditPitchDeck {
        edit: PitchDeckEdit,
    },
    SetCharacterGender {
        name: String,
        gender: scrupulous_studio_doc::Gender,
    },
    ResetCharacterGender {
        name: String,
    },
    SetSmartTypes {
        settings: scrupulous_studio_doc::SmartTypes,
    },
    SaveVersion {
        name: String,
    },
    RestoreVersion {
        id: Id,
    },
    SetProduction {
        scene: Id,
        properties: scrupulous_studio_doc::SceneProduction,
    },
    SetSceneMapping {
        scene: Id,
        mapping: scrupulous_studio_doc::SceneMapping,
    },
    ArrangeSceneMappings,
    AddTag {
        paragraph: Id,
        category: String,
        item: String,
    },
    DeleteTag {
        id: Id,
    },
    SetSchedule {
        rows: Vec<scrupulous_studio_doc::ScheduleEntry>,
    },
    SetText {
        id: Id,
        text: String,
    },
    AddAlternateDialogue {
        id: Id,
    },
    SelectAlternateDialogue {
        id: Id,
        index: usize,
    },
    DeleteAlternateDialogue {
        id: Id,
    },
    RemoveAlternateDialogue {
        id: Id,
    },
    SetSubtitleTiming {
        id: Id,
        timing: Option<scrupulous_studio_doc::SubtitleTiming>,
    },
    /// Insert a Fountain fragment at a Unicode scalar range, in one undo step.
    PasteFountain {
        id: Id,
        start: usize,
        end: usize,
        replace_all: bool,
        source: String,
    },
    ApplySceneDraft {
        edit: SceneDraftEdit,
        source: String,
    },
    /// Paste prose paragraphs using the receiving prose element.
    PasteProse {
        id: Id,
        start: usize,
        end: usize,
        replace_all: bool,
        source: String,
    },
    SetKind {
        id: Id,
        kind: Element,
    },
    SetElementDefinitions {
        definitions: Vec<scrupulous_studio_doc::ElementDefinition>,
    },
    SetElement {
        id: Id,
        name: String,
    },
    SetStyle {
        id: Id,
        style: scrupulous_studio_doc::TextStyle,
    },
    SetInlineEmphasis {
        id: Id,
        text: String,
        start: usize,
        end: usize,
    },
    ToggleStoredStyle {
        id: Id,
        start: usize,
        end: usize,
        marker: String,
    },
    Split {
        id: Id,
        offset: usize,
    }, // offset in Unicode scalar values, never bytes
    SplitToElement {
        id: Id,
        offset: usize,
        element: String,
    },
    Insert {
        after: Option<Id>,
        kind: Element,
        text: String,
    },
    InsertSubtitleCue {
        after: Option<Id>,
        start_ms: u64,
        end_ms: u64,
        text: String,
    },
    NormalizeSubtitleCues,
    Delete {
        id: Id,
    },
    MergePrevious {
        id: Id,
    },
    MoveScene {
        id: Id,
        before: Option<Id>,
    },
    SceneMeta {
        id: Id,
        synopsis: String,
        color: Color,
        omitted: bool,
    },
    NumberScenes {
        locked: bool,
    },
    ShowSceneNumbers {
        show: bool,
    },
    DualDialogue {
        id: Id,
        enabled: bool,
    },
    SetTitle {
        title: TitlePage,
        include: bool,
    },
    SetPaper {
        paper: Paper,
    },
    SetGoal {
        pages: usize,
    },
    AddNote {
        paragraph: Id,
        text: String,
    },
    UpdateNote {
        id: Id,
        text: String,
        resolved: bool,
    },
    DeleteNote {
        id: Id,
    },
    AddBeat {
        title: String,
        body: String,
        color: Color,
        x: f32,
        y: f32,
    },
    UpdateBeat {
        beat: Beat,
    },
    DeleteBeat {
        id: Id,
    },
    AddRevision {
        name: String,
        color: Color,
        date: String,
    },
    SetRevision {
        id: Option<Id>,
    },
    ClearRevisions,
    SetRevisionMode {
        enabled: bool,
    },
    SetRevisionSettings {
        settings: scrupulous_studio_doc::RevisionSettings,
    },
    UpdateRevision {
        revision: Revision,
    },
    DeleteRevision {
        id: Id,
    },
    StandardRevisions,
    SelectRevision {
        id: Id,
    },
    ReorderRevisions {
        ids: Vec<Id>,
    },
    MarkRevision {
        id: Id,
        start: usize,
        end: usize,
        clear: bool,
    },
    SetSceneNumberSettings {
        settings: scrupulous_studio_doc::SceneNumberSettings,
    },
    SetMoreContinuesSettings {
        settings: scrupulous_studio_doc::MoreContinuesSettings,
    },
    SetHeaderFooterSettings {
        settings: scrupulous_studio_doc::HeaderFooterSettings,
    },
    SetSceneNumbersLocked {
        locked: bool,
    },
    RenumberScenes {
        remove: bool,
        from: Option<Id>,
    },
    EditSceneNumber {
        id: Id,
        number: Option<String>,
    },
    LockPages,
    LockInsertedPages,
    UnlockInsertedPages,
    UnlockAllPages,
    RelockPages {
        paragraph: Id,
    },
    AdjustLockedPage {
        label: String,
        paragraph: Id,
        offset: usize,
    },
    EditLockedPageNumber {
        label: String,
        number: String,
    },
    LockNewPage {
        paragraph: Id,
        offset: usize,
        label: String,
    },
    UnlockPage {
        label: String,
    },
    ReplaceAll {
        query: String,
        replacement: String,
        match_case: bool,
        element_name: Option<String>,
    },
    RenameCharacter {
        old_name: String,
        prose_name: String,
        new_name: String,
        mentions: Vec<rename::Match>,
    },
}

struct Snapshot {
    document: Document,
    selected: Id,
}

// Account for each snapshot once, rather than walking every retained document on
// every edit. A deque also releases the oldest snapshot without shifting history.
#[derive(Default)]
struct History {
    entries: std::collections::VecDeque<(Snapshot, usize)>,
    bytes: usize,
}

impl History {
    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn push(&mut self, snapshot: Snapshot) {
        let bytes = snapshot.document.estimated_bytes();
        self.bytes = self.bytes.saturating_add(bytes);
        self.entries.push_back((snapshot, bytes));
        while self.entries.len() > 64 || (self.bytes > 16 * 1024 * 1024 && self.entries.len() > 1) {
            if let Some((_, bytes)) = self.entries.pop_front() {
                self.bytes = self.bytes.saturating_sub(bytes);
            }
        }
    }

    fn pop(&mut self) -> Option<Snapshot> {
        let (snapshot, bytes) = self.entries.pop_back()?;
        self.bytes = self.bytes.saturating_sub(bytes);
        Some(snapshot)
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum EditGroup {
    Text(Id),
    StorageBinText(Id, usize),
    StorageBinNote(Id),
    SubtitleTiming(Id),
    SceneMapping(Id),
    Fountain,
    StoryboardHeading(Id),
    StoryboardText(Id),
    StoryboardStyle(Id),
    PitchDeckText(Id),
    PitchDeckImage(Id, bool),
    PitchDeckBackground(Id),
    PitchDeckObjectAppearance(Id, Id),
}
pub struct Session {
    pub document: Document,
    pub selected: Id,
    pub path: Option<PathBuf>,
    pub layout: Layout,
    pagination_cache: PaginationCache,
    saved: Document,
    /// Most recent editor insertion point, kept outside draft state and undo history.
    cursor_position: Option<SavedCursorPosition>,
    undo: History,
    redo: History,
    merge: Option<EditGroup>,
    pub generation: u64,
    /// Generation and paragraph id for the most recent single-paragraph text edit.
    pub last_text_edit: Option<(u64, Id)>,
}
impl Session {
    pub fn new(document: Document) -> Result<Self> {
        document.validate()?;
        let selected = document
            .paragraphs
            .iter()
            .find(|p| p.kind.is_printed())
            .or_else(|| document.paragraphs.first())
            .map(|p| p.id)
            .unwrap_or(1);
        let mut pagination_cache = PaginationCache::default();
        let layout = pagination_cache.paginate(&document);
        let cursor_position = document
            .writer_preferences
            .save_cursor_position
            .then_some(document.saved_cursor_position)
            .flatten();
        Ok(Self {
            saved: document.clone(),
            document,
            cursor_position,
            selected,
            path: None,
            layout,
            pagination_cache,
            undo: History::default(),
            redo: History::default(),
            merge: None,
            generation: 0,
            last_text_edit: None,
        })
    }
    pub fn blank() -> Self {
        Self::from_valid(Document::default())
    }
    pub fn blank_subtitles() -> Self {
        let mut cue = Paragraph::new(1, Element::Dialogue, "");
        cue.subtitle_timing = Some(scrupulous_studio_doc::SubtitleTiming {
            start_ms: 0,
            end_ms: 2_500,
        });
        let document = Document {
            title_page: TitlePage {
                title: "Untitled Subtitles".into(),
                ..TitlePage::default()
            },
            paragraphs: vec![cue],
            ..Document::default()
        };
        Self::from_valid(document)
    }
    pub fn blank_novel() -> Self {
        Self::from_valid(Document::new_novel())
    }
    pub fn blank_academic_writing() -> Self {
        Self::from_valid(Document::new_academic_writing())
    }
    pub fn blank_multi_cam_sitcom() -> Self {
        Self::from_valid(Document::new_multi_cam_sitcom())
    }
    pub fn blank_storyboard() -> Self {
        Self::from_valid(Document::new_storyboard())
    }
    pub fn blank_pitch_deck() -> Self {
        Self::from_valid(Document::new_pitch_deck())
    }
    pub fn sample() -> Result<Self> {
        let mut s = Self::new(sample::document()?)?;
        if let Some(id) = s
            .document
            .paragraphs
            .iter()
            .find(|p| p.kind == Element::Action)
            .map(|p| p.id)
        {
            s.selected = id;
        }
        Ok(s)
    }
    fn from_valid(document: Document) -> Self {
        let selected = document
            .paragraphs
            .iter()
            .find(|p| p.kind.is_printed())
            .or_else(|| document.paragraphs.first())
            .map(|p| p.id)
            .unwrap_or(1);
        let mut pagination_cache = PaginationCache::default();
        let layout = pagination_cache.paginate(&document);
        let cursor_position = document
            .writer_preferences
            .save_cursor_position
            .then_some(document.saved_cursor_position)
            .flatten();
        Self {
            saved: document.clone(),
            document,
            cursor_position,
            selected,
            path: None,
            layout,
            pagination_cache,
            undo: History::default(),
            redo: History::default(),
            merge: None,
            generation: 0,
            last_text_edit: None,
        }
    }
    pub fn page_metrics(&self) -> scrupulous_studio_layout::PageMetrics {
        self.pagination_cache.metrics()
    }

    pub fn dirty(&self) -> bool {
        self.document != self.saved
    }
    pub fn saved_document(&self) -> &Document {
        &self.saved
    }
    pub fn set_cursor_position(&mut self, position: Option<SavedCursorPosition>) {
        self.cursor_position = position;
    }
    pub fn cursor_position(&self) -> Option<SavedCursorPosition> {
        self.cursor_position
    }
    /// Return a clone with the latest cursor metadata attached for persistence.
    pub fn document_with_cursor_position(&self) -> Document {
        let mut document = self.document.clone();
        document.saved_cursor_position = if document.writer_preferences.save_cursor_position {
            self.cursor_position.and_then(|position| {
                document
                    .paragraph(position.paragraph)
                    .map(|paragraph| SavedCursorPosition {
                        paragraph: position.paragraph,
                        offset: position.offset.min(paragraph.text.chars().count()),
                    })
            })
        } else {
            None
        };
        document
    }
    pub fn set_writer_preferences(
        &mut self,
        preferences: scrupulous_studio_doc::WriterPreferences,
    ) {
        if !preferences.save_cursor_position {
            self.cursor_position = None;
        }
        let automatic = preferences.automatic_character_continued;
        if self.document.writer_preferences == preferences
            && self.saved.writer_preferences == preferences
            && self.document.more_continues.automatic_character_continued == automatic
            && self.saved.more_continues.automatic_character_continued == automatic
        {
            return;
        }
        let layout_changed = self.document.writer_preferences != preferences
            || self.document.more_continues.automatic_character_continued != automatic;
        self.document.writer_preferences = preferences.clone();
        self.document.more_continues.automatic_character_continued =
            preferences.automatic_character_continued;
        self.saved.writer_preferences = preferences.clone();
        self.saved.more_continues.automatic_character_continued =
            preferences.automatic_character_continued;
        if layout_changed {
            self.refresh();
        }
    }
    pub fn checkpoint(&mut self) {
        self.saved = self.document.clone();
        self.merge = None;
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn select(&mut self, id: Id) {
        if self.document.paragraph(id).is_some() {
            if self.selected != id {
                self.merge = None;
            }
            self.selected = id;
        }
    }
    pub fn end_typing_group(&mut self) {
        self.merge = None;
    }
    /// Replace the screenplay parsed from a live Fountain editor as one undoable edit group.
    pub fn replace_fountain_document(&mut self, mut document: Document) -> Result<()> {
        reconcile_fountain_document(&self.document, &mut document)?;
        document.rebuild_script_dictionary();
        document.validate()?;
        if document == self.document {
            return Ok(());
        }
        if self.merge != Some(EditGroup::Fountain) {
            self.undo.push(Snapshot {
                document: std::mem::replace(&mut self.document, document),
                selected: self.selected,
            });
        } else {
            self.document = document;
        }
        self.redo.clear();
        self.merge = Some(EditGroup::Fountain);
        if self.document.paragraph(self.selected).is_none() {
            self.selected = self
                .document
                .paragraphs
                .iter()
                .find(|paragraph| paragraph.kind.is_printed())
                .or_else(|| self.document.paragraphs.first())
                .map_or(1, |paragraph| paragraph.id);
        }
        self.refresh();
        Ok(())
    }
    pub fn execute(&mut self, command: Command) -> Result<()> {
        if let Command::SetSubtitleTiming { id, timing } = command {
            let at = index(&self.document, id)?;
            if timing.is_some_and(|timing| timing.end_ms <= timing.start_ms) {
                return Err(Error::Invalid(
                    "Subtitle cue end time must follow its start time".into(),
                ));
            }
            if self.document.paragraphs[at].subtitle_timing == timing {
                return Ok(());
            }
            let merge_id = Some(EditGroup::SubtitleTiming(id));
            if merge_id != self.merge {
                self.undo.push(Snapshot {
                    document: self.document.clone(),
                    selected: self.selected,
                });
            }
            self.redo.clear();
            self.merge = merge_id;
            self.document.paragraphs[at].subtitle_timing = timing;
            self.refresh();
            return Ok(());
        }
        if let Command::SetText { id, text } = command {
            let at = index(&self.document, id)?;
            let p_ref = &self.document.paragraphs[at];
            let is_action = p_ref.kind == Element::Action;
            let should_promote =
                self.document.kind.is_screenplay() && is_action && starts_scene_heading(&text);

            if p_ref.text == text && !should_promote {
                return Ok(());
            }

            let merge_id = Some(EditGroup::Text(id));
            if merge_id != self.merge {
                self.undo.push(Snapshot {
                    document: self.document.clone(),
                    selected: self.selected,
                });
            }
            self.redo.clear();
            self.merge = merge_id;

            let scene_number = if should_promote && self.document.scene_numbers_locked {
                Some(inserted_number(&self.document, at))
            } else {
                None
            };
            let text_val = if should_promote {
                text.to_uppercase()
            } else if p_ref.kind == Element::Parenthetical {
                format_parenthetical_text(&text)
            } else {
                text
            };
            self.document.edit_text(id, text_val)?;
            if should_promote {
                let p_mut = para(&mut self.document, id)?;
                p_mut.kind = Element::SceneHeading;
                p_mut.definition = None;
                p_mut.style_override = false;
                p_mut.style.bold = true;
                p_mut.scene_number = scene_number;
            }
            self.refresh();
            self.last_text_edit = Some((self.generation, id));
            return Ok(());
        }

        let merge_id = match &command {
            Command::EditStorageBins {
                edit: StorageBinEdit::SetText { id, block, .. },
            } => Some(EditGroup::StorageBinText(*id, *block)),
            Command::EditStorageBins {
                edit: StorageBinEdit::SetNote { id, .. },
            } => Some(EditGroup::StorageBinNote(*id)),
            Command::EditStoryboard {
                edit: StoryboardEdit::SetDrawingStyle { shot, .. },
            } => Some(EditGroup::StoryboardStyle(*shot)),
            Command::EditStoryboard {
                edit: StoryboardEdit::SetHeading { scene, .. },
            } => Some(EditGroup::StoryboardHeading(*scene)),
            Command::EditStoryboard {
                edit: StoryboardEdit::SetShotText { shot, .. },
            } => Some(EditGroup::StoryboardText(*shot)),
            Command::EditPitchDeck { edit } if edit.is_text_edit() => {
                edit.slide().map(EditGroup::PitchDeckText)
            }
            Command::EditPitchDeck {
                edit: PitchDeckEdit::SetBackgroundColor { slide, .. },
            } => Some(EditGroup::PitchDeckBackground(*slide)),
            Command::EditPitchDeck {
                edit: PitchDeckEdit::SetObjectAppearance { slide, object, .. },
            } => Some(EditGroup::PitchDeckObjectAppearance(*slide, *object)),
            Command::EditPitchDeck { edit } => edit.is_image_adjustment().and_then(|background| {
                edit.slide()
                    .map(|slide| EditGroup::PitchDeckImage(slide, background))
            }),
            Command::SetSceneMapping { scene, .. } => Some(EditGroup::SceneMapping(*scene)),
            _ => None,
        };
        let should_push_undo = merge_id.is_none() || merge_id != self.merge;
        // Mutate a candidate and validate it before committing. Errors leave history untouched.
        let mut candidate = self.document.clone();
        let mut selected = self.selected;
        apply(&mut candidate, &mut selected, command)?;
        candidate.rebuild_script_dictionary();
        candidate.validate()?;
        if candidate == self.document {
            return Ok(());
        }
        let previous = std::mem::replace(&mut self.document, candidate);
        if should_push_undo {
            self.undo.push(Snapshot {
                document: previous,
                selected: self.selected,
            });
        }
        self.redo.clear();
        self.merge = merge_id;
        self.selected = selected;
        self.refresh();
        Ok(())
    }
    pub fn execute_batch(&mut self, commands: impl IntoIterator<Item = Command>) -> Result<()> {
        let mut candidate = self.document.clone();
        let mut selected = self.selected;
        for command in commands {
            apply(&mut candidate, &mut selected, command)?;
        }
        candidate.rebuild_script_dictionary();
        candidate.validate()?;
        if candidate == self.document {
            return Ok(());
        }
        self.undo.push(Snapshot {
            document: std::mem::replace(&mut self.document, candidate),
            selected: self.selected,
        });
        self.redo.clear();
        self.merge = None;
        self.selected = selected;
        self.refresh();
        Ok(())
    }
    fn refresh(&mut self) {
        self.layout = self.pagination_cache.paginate(&self.document);
        self.generation = self.generation.saturating_add(1);
        self.last_text_edit = None;
    }
    pub fn undo(&mut self) -> bool {
        if let Some(old) = self.undo.pop() {
            self.redo.push(Snapshot {
                document: std::mem::replace(&mut self.document, old.document),
                selected: self.selected,
            });
            self.selected = old.selected;
            self.merge = None;
            self.refresh();
            true
        } else {
            false
        }
    }
    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo.pop() {
            self.undo.push(Snapshot {
                document: std::mem::replace(&mut self.document, next.document),
                selected: self.selected,
            });
            self.selected = next.selected;
            self.merge = None;
            self.refresh();
            true
        } else {
            false
        }
    }
}

/// Keep Fountain edits connected to the existing screenplay model. Fountain carries the
/// printable text, but several production and formatting fields live only in the document.
fn reconcile_fountain_document(previous: &Document, parsed: &mut Document) -> Result<()> {
    let old_paragraphs = &previous.paragraphs;
    let new_paragraphs = &parsed.paragraphs;

    // First anchor unchanged paragraphs in order. This lets insertions near the beginning
    // retain IDs for the rest of the screenplay without requiring a quadratic diff.
    let mut old_by_text: std::collections::HashMap<
        (u8, String),
        std::collections::VecDeque<usize>,
    > = std::collections::HashMap::new();
    for (index, paragraph) in old_paragraphs.iter().enumerate() {
        old_by_text
            .entry((fountain_kind_key(paragraph.kind), paragraph.text.clone()))
            .or_default()
            .push_back(index);
        // The serializer writes Shot and General paragraphs with Fountain's forced-action
        // marker. Recover their original kinds when their unchanged text comes back as Action.
        if matches!(paragraph.kind, Element::Shot | Element::General) {
            old_by_text
                .entry((fountain_kind_key(Element::Action), paragraph.text.clone()))
                .or_default()
                .push_back(index);
        }
    }
    let mut anchors = Vec::new();
    let mut old_cursor = 0;
    for (new_index, paragraph) in new_paragraphs.iter().enumerate() {
        let key = (fountain_kind_key(paragraph.kind), paragraph.text.clone());
        let Some(indices) = old_by_text.get_mut(&key) else {
            continue;
        };
        while indices.front().is_some_and(|index| *index < old_cursor) {
            indices.pop_front();
        }
        if let Some(index) = indices.pop_front() {
            anchors.push((index, new_index));
            old_cursor = index + 1;
        }
    }

    // Pair changed paragraphs between unchanged anchors when both sides have the same
    // shape. This preserves metadata on ordinary line edits while leaving inserted rows new.
    let mut pairs = Vec::new();
    let (mut old_start, mut new_start) = (0, 0);
    for &(old_anchor, new_anchor) in anchors.iter().chain(std::iter::once(&(
        old_paragraphs.len(),
        new_paragraphs.len(),
    ))) {
        pair_equal_gaps(
            old_paragraphs,
            new_paragraphs,
            old_start,
            old_anchor,
            new_start,
            new_anchor,
            &mut pairs,
        );
        if old_anchor < old_paragraphs.len() {
            pairs.push((old_anchor, new_anchor));
            old_start = old_anchor + 1;
            new_start = new_anchor + 1;
        }
    }

    let mut next_id = previous.next_id;
    let mut old_to_new = std::collections::BTreeMap::new();
    let mut parser_to_final = std::collections::BTreeMap::new();
    let pair_by_new: std::collections::HashMap<usize, usize> =
        pairs.iter().map(|(old, new)| (*new, *old)).collect();
    for (new_index, paragraph) in parsed.paragraphs.iter_mut().enumerate() {
        let parser_id = paragraph.id;
        if let Some(&old_index) = pair_by_new.get(&new_index) {
            let old = &old_paragraphs[old_index];
            paragraph.id = old.id;
            if paragraph.kind == Element::Action
                && matches!(old.kind, Element::Shot | Element::General)
                && paragraph.text == old.text
            {
                paragraph.kind = old.kind;
            }
            old_to_new.insert(old.id, old.id);
            if old.kind == paragraph.kind {
                paragraph.style = old.style;
                paragraph.definition = old.definition.clone();
                paragraph.style_override = old.style_override;
                paragraph.color = old.color;
                paragraph.omitted = old.omitted;
                paragraph.revision = old.revision;
                if paragraph.text == old.text {
                    paragraph.style_ranges = old.style_ranges.clone();
                    paragraph.revision_ranges = old.revision_ranges.clone();
                    paragraph.deletion_marks = old.deletion_marks.clone();
                }
            }
        } else {
            paragraph.id = allocate_reconciled_id(&mut next_id)?;
        }
        parser_to_final.insert(parser_id, paragraph.id);
    }

    // Keep the parts of the document model that Fountain does not represent.
    parsed.character_genders = previous.character_genders.clone();
    parsed.smart_types = previous.smart_types.clone();
    parsed.element_definitions = previous.element_definitions.clone();
    parsed.storage_bins = previous.storage_bins.clone();
    parsed.kind = previous.kind;
    parsed.versions = previous.versions.clone();
    parsed.revisions = previous.revisions.clone();
    parsed.active_revision = previous.active_revision;
    parsed.revision_settings = previous.revision_settings.clone();
    parsed.scene_number_settings = previous.scene_number_settings.clone();
    parsed.more_continues = previous.more_continues.clone();
    parsed.header_footer = previous.header_footer.clone();
    parsed.locked_pages = previous.locked_pages.clone();
    parsed.paper = previous.paper;
    parsed.show_scene_numbers = previous.show_scene_numbers;
    parsed.scene_numbers_locked = previous.scene_numbers_locked;
    parsed.include_title_page = previous.include_title_page;
    parsed.page_goal = previous.page_goal;
    if !parsed.include_title_page {
        // The Fountain source has no title-page block to edit when title-page inclusion
        // is off, so retain the screenplay's stored title-page fields in that case.
        parsed.title_page.title = previous.title_page.title.clone();
        parsed.title_page.credit = previous.title_page.credit.clone();
        parsed.title_page.author = previous.title_page.author.clone();
        parsed.title_page.source = previous.title_page.source.clone();
        parsed.title_page.draft_date = previous.title_page.draft_date.clone();
        parsed.title_page.contact = previous.title_page.contact.clone();
    }
    parsed.title_page.formats = previous.title_page.formats.clone();
    parsed.title_page.image = previous.title_page.image.clone();
    parsed.fdx_source = None;
    parsed.highland_source = previous.highland_source.clone();

    let remap_paragraph = |id: Id| old_to_new.get(&id).copied();
    parsed.production = previous
        .production
        .iter()
        .filter_map(|(id, value)| remap_paragraph(*id).map(|new_id| (new_id, value.clone())))
        .collect();
    parsed.scene_mappings = previous
        .scene_mappings
        .iter()
        .filter_map(|(id, value)| remap_paragraph(*id).map(|new_id| (new_id, value.clone())))
        .collect();
    parsed.tags = previous
        .tags
        .iter()
        .filter_map(|tag| {
            remap_paragraph(tag.paragraph).map(|paragraph| {
                let mut tag = tag.clone();
                tag.paragraph = paragraph;
                tag
            })
        })
        .collect();
    parsed.schedule = previous
        .schedule
        .iter()
        .filter_map(|entry| match entry {
            ScheduleEntry::Scene {
                scene,
                day,
                minutes,
            } => remap_paragraph(*scene).map(|scene| ScheduleEntry::Scene {
                scene,
                day: *day,
                minutes: *minutes,
            }),
            ScheduleEntry::Break {
                label,
                day,
                minutes,
            } => Some(ScheduleEntry::Break {
                label: label.clone(),
                day: *day,
                minutes: *minutes,
            }),
        })
        .collect();
    parsed.beats = previous
        .beats
        .iter()
        .filter_map(|beat| {
            let mut beat = beat.clone();
            if let Some(scene) = beat.scene {
                beat.scene = remap_paragraph(scene);
                beat.scene?;
            }
            Some(beat)
        })
        .collect();

    // Parsed Fountain notes retain their corresponding old IDs where possible. Resolved
    // notes are not emitted by Fountain, so preserve them as document-only annotations.
    let mut old_notes: std::collections::HashMap<(Id, String), std::collections::VecDeque<Id>> =
        std::collections::HashMap::new();
    for note in &previous.notes {
        if let Some(paragraph) = remap_paragraph(note.paragraph) {
            old_notes
                .entry((paragraph, note.text.clone()))
                .or_default()
                .push_back(note.id);
        }
    }
    let mut notes = Vec::new();
    for mut note in parsed.notes.drain(..) {
        let Some(paragraph) = parser_to_final.get(&note.paragraph).copied() else {
            continue;
        };
        note.paragraph = paragraph;
        if let Some(ids) = old_notes.get_mut(&(note.paragraph, note.text.clone()))
            && let Some(id) = ids.pop_front()
        {
            note.id = id;
        } else {
            note.id = allocate_reconciled_id(&mut next_id)?;
        }
        notes.push(note);
    }
    notes.extend(previous.notes.iter().filter_map(|note| {
        if !note.resolved {
            return None;
        }
        let paragraph = remap_paragraph(note.paragraph)?;
        Some(Note {
            paragraph,
            ..note.clone()
        })
    }));
    parsed.notes = notes;
    parsed.next_id = next_id.max(parsed.next_id);
    Ok(())
}

fn pair_equal_gaps(
    old: &[Paragraph],
    new: &[Paragraph],
    old_start: usize,
    old_end: usize,
    new_start: usize,
    new_end: usize,
    pairs: &mut Vec<(usize, usize)>,
) {
    if old_end - old_start != new_end - new_start {
        return;
    }
    for offset in 0..old_end - old_start {
        if old[old_start + offset].kind == new[new_start + offset].kind {
            pairs.push((old_start + offset, new_start + offset));
        }
    }
}

fn allocate_reconciled_id(next_id: &mut Id) -> Result<Id> {
    let id = *next_id;
    *next_id = next_id
        .checked_add(1)
        .ok_or_else(|| Error::Invalid("Identifier limit reached".into()))?;
    Ok(id)
}

fn fountain_kind_key(kind: Element) -> u8 {
    match kind {
        Element::SceneHeading => 0,
        Element::Action => 1,
        Element::Character => 2,
        Element::Dialogue => 3,
        Element::Parenthetical => 4,
        Element::Transition => 5,
        Element::Shot => 6,
        Element::General => 7,
        Element::Centered => 8,
        Element::Lyrics => 9,
        Element::Section => 10,
        Element::Synopsis => 11,
        Element::PageBreak => 12,
    }
}
fn index(d: &Document, id: Id) -> Result<usize> {
    d.index(id)
        .ok_or_else(|| Error::Invalid(format!("Element {id} does not exist")))
}
fn para(d: &mut Document, id: Id) -> Result<&mut Paragraph> {
    let i = index(d, id)?;
    d.paragraphs
        .get_mut(i)
        .ok_or_else(|| Error::Invalid("Element not found".into()))
}
fn byte_offset(text: &str, offset: usize) -> Result<usize> {
    if offset == text.chars().count() {
        Ok(text.len())
    } else {
        text.char_indices()
            .nth(offset)
            .map(|(i, _)| i)
            .ok_or_else(|| Error::Invalid("Cursor offset is outside element".into()))
    }
}
fn cleanup(d: &mut Document, id: Id, replacement: Option<Id>) {
    d.production.remove(&id);
    d.scene_mappings.remove(&id);
    d.schedule.retain(
        |r| !matches!(r,scrupulous_studio_doc::ScheduleEntry::Scene{scene,..} if *scene==id),
    );
    if let Some(to) = replacement {
        for t in &mut d.tags {
            if t.paragraph == id {
                t.paragraph = to;
            }
        }
    } else {
        d.tags.retain(|t| t.paragraph != id);
    }
    if let Some(to) = replacement {
        for n in &mut d.notes {
            if n.paragraph == id {
                n.paragraph = to;
            }
        }
    } else {
        d.notes.retain(|n| n.paragraph != id);
    }
    for b in &mut d.beats {
        if b.scene == Some(id) {
            b.scene = None;
        }
    }
}

fn merge_adjacent_paragraphs(d: &mut Document, selected: &mut Id, at: usize) {
    let right = d.paragraphs.remove(at);
    let revision = d.recording_revision();
    let left = &mut d.paragraphs[at - 1];
    let offset = left.text.chars().count();
    production_edit::merge_annotations(left, &right, revision);
    left.text.push_str(&right.text);
    *selected = left.id;
    for lock in &mut d.locked_pages {
        if lock.paragraph == right.id {
            lock.paragraph = *selected;
            lock.offset += offset;
        }
    }
    cleanup(d, right.id, Some(*selected));
}
fn assign_numbers(d: &mut Document) {
    let mut n = 1;
    for p in &mut d.paragraphs {
        if p.kind == Element::SceneHeading && !p.text.trim().is_empty() {
            p.scene_number = Some(n.to_string());
            n += 1;
        }
    }
}
fn inserted_number(d: &Document, at: usize) -> String {
    scrupulous_studio_doc::inserted_scene_number(d, at)
}
pub fn format_parenthetical_text(text: &str) -> String {
    if scrupulous_studio_doc::emphasis::may_contain(text) {
        let visible = scrupulous_studio_doc::emphasis::plain_text(text);
        if visible.starts_with('(') && visible.ends_with(')') {
            return text.to_owned();
        }
    }
    if text == "(" || text == ")" {
        return "()".into();
    }
    let inner = text.strip_prefix('(').unwrap_or(text);
    let inner = inner.strip_suffix(')').unwrap_or(inner);
    format!("({inner})")
}
fn starts_scene_heading(text: &str) -> bool {
    text.trim_start().get(..4).is_some_and(|prefix| {
        prefix.eq_ignore_ascii_case("INT.") || prefix.eq_ignore_ascii_case("EXT.")
    })
}
fn apply(d: &mut Document, selected: &mut Id, c: Command) -> Result<()> {
    if production_edit::apply(d, *selected, &c)? {
        return Ok(());
    }
    match c {
        Command::EditStorageBins { edit } => storage_bins::apply(d, selected, edit)?,
        Command::SetSubtitleTiming { id, timing } => {
            if timing.is_some_and(|timing| timing.end_ms <= timing.start_ms) {
                return Err(Error::Invalid(
                    "Subtitle cue end time must follow its start time".into(),
                ));
            }
            para(d, id)?.subtitle_timing = timing;
        }
        Command::AddAlternateDialogue { id } => {
            if !d.kind.is_screenplay() {
                return Err(Error::Invalid(
                    "Alternate dialogue is only available in screenplays".into(),
                ));
            }
            let paragraph = para(d, id)?;
            if paragraph.kind != Element::Dialogue {
                return Err(Error::Invalid(
                    "Alternate dialogue can only be added to dialogue paragraphs".into(),
                ));
            }
            paragraph.add_alternate_dialogue();
        }
        Command::SelectAlternateDialogue { id, index } => {
            let paragraph = para(d, id)?;
            if paragraph.kind != Element::Dialogue {
                return Err(Error::Invalid("Expected a dialogue paragraph".into()));
            }
            paragraph.select_alternate_dialogue(index);
        }
        Command::DeleteAlternateDialogue { id } => {
            let paragraph = para(d, id)?;
            if paragraph.kind != Element::Dialogue {
                return Err(Error::Invalid("Expected a dialogue paragraph".into()));
            }
            paragraph.delete_current_alternate_dialogue();
        }
        Command::RemoveAlternateDialogue { id } => {
            let paragraph = para(d, id)?;
            if paragraph.kind != Element::Dialogue {
                return Err(Error::Invalid("Expected a dialogue paragraph".into()));
            }
            paragraph.remove_alternate_dialogue();
        }
        Command::EditStoryboard { edit } => storyboard::apply(d, edit)?,
        Command::EditPitchDeck { edit } => pitch_deck::apply(d, edit)?,
        Command::SetCharacterGender { name, gender } => {
            gender::assign(d, &name, Some(gender))?;
        }
        Command::ResetCharacterGender { name } => gender::assign(d, &name, None)?,
        Command::SetSmartTypes { settings } => d.smart_types = settings,
        Command::SetElementDefinitions { definitions } => {
            for index in 0..d.paragraphs.len() {
                if d.paragraphs[index].style == d.element_format(&d.paragraphs[index]).style {
                    d.paragraphs[index].style_override = false;
                }
            }
            d.element_definitions = definitions;
            if let Some(heading) = d.element_definition("Scene Heading") {
                let (bold, underline, before) = (
                    heading.style.bold,
                    heading.style.underline,
                    heading.space_before.clamp(0.0, 6.0) as u8,
                );
                d.writer_preferences.bold_scene_headings = bold;
                d.writer_preferences.underline_scene_headings = underline;
                d.writer_preferences.scene_heading_spacing = before;
            }
            for index in 0..d.paragraphs.len() {
                let format = d.element_format(&d.paragraphs[index]);
                if d.paragraphs[index].definition.is_some()
                    && d.paragraphs[index].kind != format.kind()
                {
                    let previous = d.paragraphs[index].clone();
                    apply(
                        d,
                        selected,
                        Command::SetKind {
                            id: previous.id,
                            kind: format.kind(),
                        },
                    )?;
                    d.paragraphs[index].definition = previous.definition;
                    d.paragraphs[index].style_override = previous.style_override;
                    d.paragraphs[index].style = previous.style;
                }
                if !d.paragraphs[index].style_override {
                    d.paragraphs[index].style = format.style;
                }
            }
        }
        Command::SetElement { id, name } => {
            let format = d
                .element_definitions
                .iter()
                .find(|def| def.name == name)
                .cloned()
                .ok_or_else(|| Error::Invalid("Element definition not found".into()))?;
            apply(
                d,
                selected,
                Command::SetKind {
                    id,
                    kind: format.kind(),
                },
            )?;
            let p = para(d, id)?;
            p.definition = Some(name);
            p.style_override = false;
            p.style = format.style;
        }
        Command::SaveVersion { name } => {
            let ts = current_timestamp();
            let name = if name.trim().is_empty() {
                format!("Draft · {ts}")
            } else {
                name
            };
            let id = d.allocate_id()?;
            let mut snapshot = d.clone();
            snapshot.versions.clear();
            snapshot.highland_source = None;
            let snapshot =
                serde_json::to_string(&snapshot).map_err(|e| Error::Invalid(e.to_string()))?;
            while d.versions.len() >= scrupulous_studio_doc::MAX_SAVED_VERSIONS {
                d.versions.remove(0);
            }
            d.versions.push(scrupulous_studio_doc::ScriptVersion {
                id,
                name,
                snapshot: snapshot.into(),
                timestamp: Some(ts),
            });
        }
        Command::RestoreVersion { id } => {
            let v = d
                .versions
                .iter()
                .find(|v| v.id == id)
                .ok_or_else(|| Error::Invalid("Version not found".into()))?;
            let mut restored: Document =
                serde_json::from_str(&v.snapshot).map_err(|e| Error::Invalid(e.to_string()))?;
            if !restored.versions.is_empty() {
                return Err(Error::Invalid(
                    "Nested version snapshots are not supported".into(),
                ));
            }
            let legacy = serde_json::from_str::<serde_json::Value>(&v.snapshot)
                .map_err(|e| Error::Invalid(e.to_string()))?
                .get("revision_settings")
                .is_none();
            restored.migrate_production(legacy);
            restored.highland_source = d.highland_source.clone();
            restored.validate()?;
            restored.versions = d.versions.clone();
            restored.next_id = restored.next_id.max(d.next_id);
            *selected = restored
                .paragraphs
                .iter()
                .find(|p| p.kind.is_printed())
                .map_or(1, |p| p.id);
            *d = restored;
        }
        Command::SetSceneMapping { scene, mapping } => {
            if para(d, scene)?.kind != Element::SceneHeading {
                return Err(Error::Invalid("Select a scene to map".into()));
            }
            if mapping == scrupulous_studio_doc::SceneMapping::default() {
                d.scene_mappings.remove(&scene);
            } else {
                d.scene_mappings.insert(scene, mapping);
            }
        }
        Command::ArrangeSceneMappings => {
            d.scene_mappings.retain(|_, mapping| {
                mapping.position = None;
                *mapping != scrupulous_studio_doc::SceneMapping::default()
            });
        }
        Command::SetProduction { scene, properties } => {
            if para(d, scene)?.kind != Element::SceneHeading {
                return Err(Error::Invalid("Select a scene".into()));
            }
            d.production.insert(scene, properties);
        }
        Command::AddTag {
            paragraph,
            category,
            item,
        } => {
            index(d, paragraph)?;
            let id = d.allocate_id()?;
            d.tags.push(scrupulous_studio_doc::Tag {
                id,
                paragraph,
                category,
                item,
            });
        }
        Command::DeleteTag { id } => d.tags.retain(|t| t.id != id),
        Command::SetSchedule { rows } => d.schedule = rows,
        Command::PasteFountain {
            id,
            start,
            end,
            replace_all,
            source,
        } => {
            clipboard::paste(d, selected, id, start..end, replace_all, &source, false)?;
        }
        Command::ApplySceneDraft { edit, source } => {
            scene_draft::apply(d, selected, edit, &source)?;
        }
        Command::PasteProse {
            id,
            start,
            end,
            replace_all,
            source,
        } => {
            clipboard::paste(d, selected, id, start..end, replace_all, &source, true)?;
        }
        Command::SetText { id, text } => {
            let at = index(d, id)?;
            let current_kind = d.paragraphs[at].kind;
            let is_action = current_kind == Element::Action;
            let should_promote = d.kind.is_screenplay() && is_action && starts_scene_heading(&text);
            let scene_number = if should_promote && d.scene_numbers_locked {
                Some(inserted_number(d, at))
            } else {
                None
            };
            let text = if should_promote {
                text.to_uppercase()
            } else if current_kind == Element::Parenthetical {
                format_parenthetical_text(&text)
            } else {
                text
            };
            d.edit_text(id, text)?;
            let p = para(d, id)?;
            if should_promote {
                p.kind = Element::SceneHeading;
                p.definition = None;
                p.style_override = false;
                p.style.bold = true;
                p.scene_number = scene_number;
            }
        }
        Command::SetKind { id, kind } => {
            let at = index(d, id)?;
            let number = if kind == Element::SceneHeading && d.scene_numbers_locked {
                Some(inserted_number(d, at))
            } else {
                None
            };
            let old = para(d, id)?.kind;
            if kind != Element::Dialogue && para(d, id)?.alternate_dialogue.is_some() {
                return Err(Error::Invalid(
                    "Remove alternate dialogue before changing this element".into(),
                ));
            }
            if kind == Element::Parenthetical {
                let wrapped = format_parenthetical_text(&para(d, id)?.text);
                d.edit_text(id, wrapped)?;
            } else if old == Element::Parenthetical && para(d, id)?.text == "()" {
                d.edit_text(id, String::new())?;
            }
            let p = para(d, id)?;
            p.kind = kind;
            p.definition = None;
            p.style_override = false;
            if old != kind {
                p.scene_number = number;
                p.style.bold = kind == Element::SceneHeading;
            }
            if kind != Element::SceneHeading {
                d.production.remove(&id);
                d.scene_mappings.remove(&id);
                d.schedule.retain(
                    |r| !matches!(r,scrupulous_studio_doc::ScheduleEntry::Scene{scene,..} if *scene==id),
                );
                for b in &mut d.beats {
                    if b.scene == Some(id) {
                        b.scene = None;
                    }
                }
            }
        }
        Command::SetStyle { id, style } => {
            let rev = d.recording_revision();
            let p = para(d, id)?;
            p.style = style;
            p.style_override = true;
            p.style_ranges.clear();
            if let Some(rev) = rev {
                p.mark_range(0, p.text.chars().count(), Some(rev));
            }
            p.sync_alternate_dialogue();
        }
        Command::SetInlineEmphasis {
            id,
            text,
            start,
            end,
        } => {
            if start > end || end > text.chars().count() {
                return Err(Error::Invalid("Invalid formatting selection".into()));
            }
            scrupulous_studio_doc::emphasis::replace_markup(d, id, text)?;
            if let Some(revision) = d.recording_revision() {
                para(d, id)?.mark_range(start, end, Some(revision));
            }
            para(d, id)?.sync_alternate_dialogue();
        }
        Command::ToggleStoredStyle {
            id,
            start,
            end,
            marker,
        } => {
            let at = index(d, id)?;
            let base = d.paragraph_style(&d.paragraphs[at]);
            let rev = d.recording_revision();
            let p = &mut d.paragraphs[at];
            let len = p.text.chars().count();
            if start > end || end > len {
                return Err(Error::Invalid("Invalid formatting selection".into()));
            }
            if let Some(ranges) = scrupulous_studio_doc::emphasis::toggle_stored_style(
                &p.text,
                start..end,
                &marker,
                base,
                &p.style_ranges,
            ) {
                if let [range] = ranges.as_slice()
                    && range.start == 0
                    && range.end == len
                {
                    p.style = range.style;
                    p.style_override = true;
                    p.style_ranges.clear();
                } else {
                    p.style = base;
                    p.style_ranges = ranges;
                }
                if let Some(rev) = rev {
                    p.mark_range(start, end, Some(rev));
                }
                p.sync_alternate_dialogue();
            }
        }
        Command::Split { id, offset } => {
            apply_split(d, selected, id, offset, None)?;
        }
        Command::SplitToElement {
            id,
            offset,
            element,
        } => {
            apply_split(d, selected, id, offset, Some(&element))?;
        }
        Command::Insert { after, kind, text } => {
            let at = after
                .map(|id| index(d, id).map(|i| i + 1))
                .transpose()?
                .unwrap_or(0);
            let id = d.allocate_id()?;
            let trimmed = text.trim_start();
            let (kind, text) = if d.kind.is_screenplay()
                && kind == Element::Action
                && (trimmed.starts_with("INT.")
                    || trimmed.starts_with("EXT.")
                    || trimmed.to_ascii_uppercase().starts_with("INT.")
                    || trimmed.to_ascii_uppercase().starts_with("EXT."))
            {
                (Element::SceneHeading, text.to_uppercase())
            } else if kind == Element::Parenthetical {
                (kind, format_parenthetical_text(&text))
            } else {
                (kind, text)
            };
            let mut p = Paragraph::new(id, kind, text);
            if let Some(rev) = d.recording_revision() {
                p.mark_range(0, p.text.chars().count(), Some(rev));
            }
            if kind == Element::SceneHeading {
                p.style.bold = true;
                if d.scene_numbers_locked {
                    p.scene_number = Some(inserted_number(d, at));
                }
            }
            d.paragraphs.insert(at, p);
            *selected = id;
        }
        Command::InsertSubtitleCue {
            after,
            start_ms,
            end_ms,
            text,
        } => {
            let at = after
                .map(|id| index(d, id).map(|i| i + 1))
                .transpose()?
                .unwrap_or(0);
            let id = d.allocate_id()?;
            let mut paragraph = Paragraph::new(id, Element::Dialogue, text);
            paragraph.subtitle_timing =
                Some(scrupulous_studio_doc::SubtitleTiming { start_ms, end_ms });
            if let Some(rev) = d.recording_revision() {
                paragraph.mark_range(0, paragraph.text.chars().count(), Some(rev));
            }
            d.paragraphs.insert(at, paragraph);
            *selected = id;
        }
        Command::NormalizeSubtitleCues => {
            let dialogue_slots: Vec<usize> = d
                .paragraphs
                .iter()
                .enumerate()
                .filter_map(|(index, paragraph)| {
                    (paragraph.kind == Element::Dialogue).then_some(index)
                })
                .collect();
            let mut dialogue: Vec<Paragraph> = dialogue_slots
                .iter()
                .map(|index| d.paragraphs[*index].clone())
                .collect();
            dialogue.sort_by_key(|paragraph| {
                paragraph
                    .subtitle_timing
                    .map_or((true, u64::MAX), |timing| (false, timing.start_ms))
            });
            for (slot, paragraph) in dialogue_slots.into_iter().zip(dialogue) {
                d.paragraphs[slot] = paragraph;
            }
        }
        Command::Delete { id } => {
            let at = index(d, id)?;
            production_edit::deleting(d, id, at);
            if d.paragraphs.len() == 1 {
                d.edit_text(id, String::new())?;
                let p = para(d, id)?;
                p.text.clear();
                p.remove_alternate_dialogue();
                p.kind = Element::Action;
                p.scene_number = None;
                cleanup(d, id, None);
            } else {
                d.paragraphs.remove(at);
                cleanup(d, id, None);
                *selected = d
                    .paragraphs
                    .get(at.min(d.paragraphs.len() - 1))
                    .map(|p| p.id)
                    .unwrap_or(1);
            }
        }
        Command::MergePrevious { id } => {
            let at = index(d, id)?;
            if at == 0 {
                return Ok(());
            }
            if d.paragraphs[at - 1].alternate_dialogue.is_some()
                || d.paragraphs[at].alternate_dialogue.is_some()
            {
                return Err(Error::Invalid(
                    "Remove alternate dialogue before merging these elements".into(),
                ));
            }
            if d.kind == scrupulous_studio_doc::DocumentKind::Novel {
                let current_is_scene_break = d.element_name(&d.paragraphs[at]) == "Scene Break";
                let prev_is_scene_break = d.element_name(&d.paragraphs[at - 1]) == "Scene Break";
                if current_is_scene_break {
                    let prev_id = d.paragraphs[at - 1].id;
                    d.paragraphs.remove(at);
                    cleanup(d, id, None);
                    *selected = prev_id;
                    return Ok(());
                } else if prev_is_scene_break {
                    let prev_id = d.paragraphs[at - 1].id;
                    d.paragraphs.remove(at - 1);
                    cleanup(d, prev_id, None);
                    *selected = id;
                    return Ok(());
                }
            }
            merge_adjacent_paragraphs(d, selected, at);
        }
        Command::MoveScene { id, before } => {
            let scenes = d.index_cards();
            let s = scenes
                .iter()
                .find(|s| s.id == id)
                .ok_or_else(|| Error::Invalid("Scene not found".into()))?;
            let target = before
                .map(|id| {
                    scenes
                        .iter()
                        .find(|s| s.id == id)
                        .map(|s| s.start)
                        .ok_or_else(|| Error::Invalid("Target scene not found".into()))
                })
                .transpose()?
                .unwrap_or(d.paragraphs.len());
            if target >= s.start && target <= s.end {
                return Ok(());
            }
            let start = s.start;
            let end = s.end;
            let body: Vec<Paragraph> = d.paragraphs.drain(start..end).collect();
            let to = if target > end {
                target - (end - start)
            } else {
                target
            };
            d.paragraphs.splice(to..to, body);
            production_edit::sort_locks(d);
            *selected = id;
        }
        Command::SceneMeta {
            id,
            synopsis,
            color,
            omitted,
        } => {
            let rev = d.recording_revision();
            let p = para(d, id)?;
            if p.kind != Element::SceneHeading {
                return Err(Error::Invalid("Select a scene heading".into()));
            }
            p.synopsis = synopsis;
            p.color = color;
            if p.omitted != omitted
                && let Some(rev) = rev
            {
                p.mark_range(0, p.text.chars().count(), Some(rev));
            }
            p.omitted = omitted;
        }
        Command::NumberScenes { locked } => {
            assign_numbers(d);
            d.scene_numbers_locked = locked;
            d.show_scene_numbers = true;
        }
        Command::ShowSceneNumbers { show } => d.show_scene_numbers = show,
        Command::DualDialogue { id, enabled } => {
            let p = para(d, id)?;
            if p.kind != Element::Character {
                return Err(Error::Invalid("Select the second character cue".into()));
            }
            p.dual = enabled;
        }
        Command::SetTitle { title, include } => {
            d.title_page = title;
            d.include_title_page = include;
        }
        Command::SetPaper { paper } => d.paper = paper,
        Command::SetGoal { pages } => d.page_goal = pages.clamp(1, 300),
        Command::AddNote { paragraph, text } => {
            index(d, paragraph)?;
            let id = d.allocate_id()?;
            d.notes.push(Note {
                id,
                paragraph,
                text,
                resolved: false,
            });
        }
        Command::UpdateNote { id, text, resolved } => {
            let n = d
                .notes
                .iter_mut()
                .find(|n| n.id == id)
                .ok_or_else(|| Error::Invalid("Note not found".into()))?;
            n.text = text;
            n.resolved = resolved;
        }
        Command::DeleteNote { id } => d.notes.retain(|n| n.id != id),
        Command::AddBeat {
            title,
            body,
            color,
            x,
            y,
        } => {
            let id = d.allocate_id()?;
            d.beats.push(Beat {
                id,
                title,
                body,
                color,
                x,
                y,
                page: None,
                scene: None,
            });
        }
        Command::UpdateBeat { beat } => {
            if let Some(page) = beat.page {
                let page_count = paginate(d).pages.len().max(1);
                if page == 0 || page > page_count {
                    return Err(Error::Invalid(format!(
                        "Beat page must be between 1 and {page_count}"
                    )));
                }
            }
            let b = d
                .beats
                .iter_mut()
                .find(|b| b.id == beat.id)
                .ok_or_else(|| Error::Invalid("Beat not found".into()))?;
            *b = beat;
        }
        Command::DeleteBeat { id } => d.beats.retain(|b| b.id != id),
        Command::AddRevision { name, color, date } => {
            let id = d.allocate_id()?;
            d.revisions.push(Revision {
                id,
                name,
                color,
                date,
                ..Default::default()
            });
            d.active_revision = Some(id);
            d.revision_settings.enabled = true;
        }
        Command::SetRevision { id } => {
            if id.is_some() {
                d.active_revision = id;
            }
            d.revision_settings.enabled = id.is_some();
        }
        Command::ClearRevisions => {
            for p in &mut d.paragraphs {
                p.revision = None;
                p.revision_ranges.clear();
                p.deletion_marks.clear();
                if let Some(alternatives) = &mut p.alternate_dialogue {
                    for variant in &mut alternatives.variants {
                        variant.revision_ranges.clear();
                        variant.deletion_marks.clear();
                    }
                }
                p.sync_alternate_dialogue();
            }
        }
        Command::RenameCharacter {
            old_name,
            prose_name,
            new_name,
            mentions,
        } => {
            rename::apply(d, &old_name, &prose_name, &new_name, &mentions)?;
        }
        Command::ReplaceAll {
            query,
            replacement,
            match_case,
            element_name,
        } => {
            if query.is_empty() || query.len() > 4096 || replacement.len() > MAX_FILE_BYTES {
                return Err(Error::Invalid("Find text must contain 1–4096 bytes".into()));
            }
            let ids: Vec<_> = d
                .paragraphs
                .iter()
                .filter(|p| {
                    element_name
                        .as_deref()
                        .is_none_or(|name| d.element_name(p) == name)
                })
                .map(|p| p.id)
                .collect();
            for id in ids {
                let text = d.paragraph(id).map(|p| p.text.clone()).unwrap_or_default();
                for (a, b) in find(&text, &query, match_case).into_iter().rev() {
                    let current = d.paragraph(id).map(|p| p.text.clone()).unwrap_or_default();
                    let value = format!("{}{}{}", &current[..a], replacement, &current[b..]);
                    if value.len() > 512 * 1024 {
                        return Err(Error::Invalid(
                            "Replacement would exceed the element text limit".into(),
                        ));
                    }
                    d.edit_text(id, value)?;
                }
            }
        }
        _ => return Err(Error::Invalid("Unsupported production command".into())),
    }
    Ok(())
}

fn apply_split(
    d: &mut Document,
    selected: &mut Id,
    id: Id,
    offset: usize,
    target_element: Option<&str>,
) -> Result<()> {
    let at = index(d, id)?;
    let next = target_element
        .map(String::from)
        .unwrap_or_else(|| d.element_format(&d.paragraphs[at]).next_element);
    let definition = d
        .element_definitions
        .iter()
        .find(|def| def.name == next)
        .cloned();
    let original = d
        .paragraph(id)
        .cloned()
        .ok_or_else(|| Error::Invalid("Element not found".into()))?;
    if original.alternate_dialogue.is_some() && offset < original.text.chars().count() {
        return Err(Error::Invalid(
            "Remove alternate dialogue before splitting this element".into(),
        ));
    }
    let p = para(d, id)?;
    p.migrate_revision();
    let byte = byte_offset(&p.text, offset)?;
    let text = p.text.get(byte..).unwrap_or_default().to_owned();
    let kind = definition
        .as_ref()
        .map_or(p.kind.after_enter(), |def| def.kind());
    p.text.truncate(byte);
    if p.text.ends_with('\n') {
        p.text.pop();
    }
    if p.kind == Element::Parenthetical {
        if p.text == "(" {
            p.text.push(')');
        } else if !p.text.is_empty() {
            p.text = format_parenthetical_text(&p.text);
        }
    }
    let text = text.strip_prefix('\n').unwrap_or(&text).to_owned();
    let text = if original.kind == Element::Parenthetical && kind != Element::Parenthetical {
        if text == ")" {
            String::new()
        } else {
            text.strip_suffix(')').unwrap_or(&text).to_owned()
        }
    } else {
        text
    };
    let new = d.allocate_id()?;
    let kind = if d.kind == scrupulous_studio_doc::DocumentKind::FreeForm {
        Element::General
    } else {
        kind
    };
    let trimmed = text.trim_start();
    let (kind, text) = if d.kind.is_screenplay()
        && kind == Element::Action
        && (trimmed.starts_with("INT.")
            || trimmed.starts_with("EXT.")
            || trimmed.to_ascii_uppercase().starts_with("INT.")
            || trimmed.to_ascii_uppercase().starts_with("EXT."))
    {
        (Element::SceneHeading, text.to_uppercase())
    } else if kind == Element::Parenthetical {
        (kind, format_parenthetical_text(&text))
    } else {
        (kind, text)
    };
    let scene_number = if kind == Element::SceneHeading && d.scene_numbers_locked {
        Some(inserted_number(d, at + 1))
    } else {
        None
    };
    let mut p = Paragraph::new(new, kind, text);
    if d.kind != scrupulous_studio_doc::DocumentKind::FreeForm
        && let Some(def) = definition
        && p.kind != Element::SceneHeading
    {
        p.definition = Some(def.name);
        p.style = def.style;
    } else if p.kind == Element::SceneHeading {
        p.style.bold = true;
        p.scene_number = scene_number;
    }
    let cut = offset + usize::from(original.text.chars().nth(offset) == Some('\n'));
    let prefix = usize::from(
        p.kind == Element::Parenthetical
            && p.text.starts_with('(')
            && original.text.chars().nth(cut) != Some('('),
    );
    production_edit::split_annotations(d, id, &original, &mut p, offset, cut, prefix);
    d.paragraphs.insert(at + 1, p);
    *selected = new;
    Ok(())
}
/// Returns non-overlapping byte ranges, always on scalar boundaries.
pub fn find(text: &str, query: &str, match_case: bool) -> Vec<(usize, usize)> {
    if query.is_empty() {
        return Vec::new();
    }
    if match_case {
        return text
            .match_indices(query)
            .map(|(i, s)| (i, i + s.len()))
            .collect();
    }
    let boundaries: Vec<usize> = text
        .char_indices()
        .map(|(i, _)| i)
        .chain(std::iter::once(text.len()))
        .collect();
    let n = query.chars().count();
    let needle = query.to_lowercase();
    let mut hits = Vec::new();
    let mut i = 0;
    while let (Some(&a), Some(&b)) = (boundaries.get(i), boundaries.get(i + n)) {
        if text.get(a..b).is_some_and(|s| s.to_lowercase() == needle) {
            hits.push((a, b));
            i += n;
        } else {
            i += 1;
        }
    }
    hits
}

pub fn command_catalog() -> serde_json::Value {
    serde_json::json!({"version":1,"offset_unit":"Unicode scalar values","commands":[
        "set_production","add_tag","delete_tag","set_schedule","save_version","restore_version",
        "set_text","add_alternate_dialogue","select_alternate_dialogue","delete_alternate_dialogue","remove_alternate_dialogue","set_kind","set_style","split","insert","delete","merge_previous","move_scene",
        "scene_meta","number_scenes","show_scene_numbers","dual_dialogue","set_title","set_paper","set_goal",
        "add_note","update_note","delete_note","add_beat","update_beat","delete_beat","add_revision",
        "set_revision","clear_revisions","replace_all","rename_character","set_character_gender","reset_character_gender",
        "set_revision_mode","set_revision_settings","select_revision","update_revision","delete_revision","standard_revisions","reorder_revisions","mark_revision",
        "set_scene_number_settings","set_more_continues_settings","set_header_footer_settings","set_scene_numbers_locked","renumber_scenes","edit_scene_number",
        "lock_pages","lock_inserted_pages","unlock_inserted_pages","unlock_all_pages","relock_pages","adjust_locked_page","edit_locked_page_number","lock_new_page","unlock_page"]})
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn history_is_bounded_and_transfers_documents_without_copying_them() {
        let mut session = Session::blank();
        let original = session.document.paragraphs.as_ptr();
        session
            .execute(Command::SetTitle {
                include: false,
                title: scrupulous_studio_doc::TitlePage {
                    title: "A changed title".into(),
                    ..Default::default()
                },
            })
            .unwrap();
        assert_eq!(
            session
                .undo
                .entries
                .back()
                .unwrap()
                .0
                .document
                .paragraphs
                .as_ptr(),
            original
        );
        let edited = session.document.paragraphs.as_ptr();
        assert!(session.undo());
        assert_eq!(session.document.paragraphs.as_ptr(), original);
        assert!(session.redo());
        assert_eq!(session.document.paragraphs.as_ptr(), edited);

        for i in 0..100 {
            session.end_typing_group();
            session
                .execute(Command::SetText {
                    id: 1,
                    text: format!("Draft {i}"),
                })
                .unwrap();
        }
        assert_eq!(session.undo.entries.len(), 64);
        let undo_steps = std::iter::from_fn(|| session.undo().then_some(())).count();
        assert_eq!(undo_steps, 64);
        assert!(session.undo.is_empty());
        assert_eq!(session.undo.bytes, 0);
        assert_eq!(session.redo.entries.len(), 64);
        session
            .execute(Command::SetText {
                id: 1,
                text: "A new branch".into(),
            })
            .unwrap();
        assert!(!session.can_redo());
        assert_eq!(session.redo.bytes, 0);

        // Byte limits also apply when the current document grows between undo and redo.
        let mut history = History::default();
        for i in 0..20 {
            let mut document = scrupulous_studio_doc::Document::default();
            document.paragraphs[0].text = format!("{i}{}", "x".repeat(1024 * 1024));
            history.push(Snapshot {
                document,
                selected: 1,
            });
        }
        assert!(history.entries.len() < 20);
        assert!(history.bytes <= 16 * 1024 * 1024);
        history.clear();
        assert_eq!(history.bytes, 0);
        assert!(history.is_empty());
    }

    #[test]
    fn unicode_split_undo_redo_and_transaction_failure() {
        let mut s = Session::blank();
        s.execute(Command::SetText {
            id: 1,
            text: "café👩🏽‍🚀".into(),
        })
        .unwrap();
        s.checkpoint();
        s.execute(Command::Split { id: 1, offset: 4 }).unwrap();
        assert_eq!(s.document.paragraphs[0].text, "café");
        assert!(s.dirty());
        assert!(s.undo());
        assert!(!s.dirty());
        assert!(s.redo());
        let before = s.document.clone();
        assert!(s.execute(Command::Split { id: 1, offset: 100 }).is_err());
        assert_eq!(s.document, before);
    }
    #[test]
    fn typing_merges_until_selection_or_save() {
        let mut s = Session::blank();
        for text in ["A", "AB", "ABC"] {
            s.execute(Command::SetText {
                id: 1,
                text: text.into(),
            })
            .unwrap();
        }
        s.undo();
        assert_eq!(s.document.paragraphs[0].text, "");
        s.redo();
        s.checkpoint();
        s.execute(Command::SetText {
            id: 1,
            text: "ABCD".into(),
        })
        .unwrap();
        s.undo();
        assert!(!s.dirty());
    }
    #[test]
    fn scene_move_preserves_notes_and_locked_numbers() {
        let mut s = Session::sample().unwrap();
        s.execute(Command::NumberScenes { locked: true }).unwrap();
        let scenes = s.document.scenes();
        let id = scenes[0].id;
        s.execute(Command::AddNote {
            paragraph: id,
            text: "note".into(),
        })
        .unwrap();
        s.execute(Command::MoveScene { id, before: None }).unwrap();
        assert_eq!(s.document.scenes().last().map(|s| s.id), Some(id));
        assert_eq!(
            s.document.paragraph(id).unwrap().scene_number.as_deref(),
            Some("1")
        );
        assert_eq!(s.document.notes[0].paragraph, id);
        s.execute(Command::Insert {
            after: Some(id),
            kind: Element::SceneHeading,
            text: "EXT. STATION - NIGHT".into(),
        })
        .unwrap();
        assert_eq!(
            s.document
                .paragraph(s.selected)
                .unwrap()
                .scene_number
                .as_deref(),
            Some("1A")
        );
    }
    #[test]
    fn invalid_references_and_nonfinite_positions_rollback() {
        let mut s = Session::blank();
        let before = s.document.clone();
        assert!(s.execute(Command::SetRevision { id: Some(999) }).is_err());
        assert!(
            s.execute(Command::AddBeat {
                title: "Bad".into(),
                body: "".into(),
                color: Color::default(),
                x: f32::NAN,
                y: 0.0
            })
            .is_err()
        );
        assert_eq!(s.document, before);
        s.execute(Command::AddBeat {
            title: "Placed".into(),
            body: String::new(),
            color: Color::default(),
            x: 0.0,
            y: 0.0,
        })
        .unwrap();
        let mut beat = s.document.beats[0].clone();
        beat.page = Some(2);
        assert!(s.execute(Command::UpdateBeat { beat }).is_err());
        assert_eq!(s.document.beats[0].page, None);
    }
    #[test]
    fn unicode_find_and_replace_is_one_undo() {
        let mut s = Session::blank();
        s.execute(Command::SetText {
            id: 1,
            text: "Été éTÉ".into(),
        })
        .unwrap();
        s.checkpoint();
        s.execute(Command::ReplaceAll {
            query: "été".into(),
            replacement: "Summer".into(),
            match_case: false,
            element_name: None,
        })
        .unwrap();
        assert_eq!(s.document.paragraphs[0].text, "Summer Summer");
        s.undo();
        assert!(!s.dirty());
    }

    #[test]
    fn action_lines_starting_with_int_or_ext_change_to_scene_heading() {
        let mut s = Session::blank();
        s.execute(Command::Insert {
            after: None,
            kind: Element::Action,
            text: "Waiting in the shadows.".into(),
        })
        .unwrap();
        let id = s.selected;
        assert_eq!(s.document.paragraph(id).unwrap().kind, Element::Action);

        s.execute(Command::SetText {
            id,
            text: "int. coffee shop - day".into(),
        })
        .unwrap();
        let p = s.document.paragraph(id).unwrap();
        assert_eq!(p.kind, Element::SceneHeading);
        assert_eq!(p.text, "INT. COFFEE SHOP - DAY");
        assert!(p.style.bold);

        s.execute(Command::Insert {
            after: Some(id),
            kind: Element::Action,
            text: "ext. street - night".into(),
        })
        .unwrap();
        let p2 = s.document.paragraph(s.selected).unwrap();
        assert_eq!(p2.kind, Element::SceneHeading);
        assert_eq!(p2.text, "EXT. STREET - NIGHT");
        assert!(p2.style.bold);
    }

    #[test]
    fn parenthetical_element_wraps_text_in_parentheses() {
        let mut s = Session::blank();
        let id = s.selected;
        s.execute(Command::SetKind {
            id,
            kind: Element::Parenthetical,
        })
        .unwrap();
        assert_eq!(s.document.paragraph(id).unwrap().text, "()");

        s.execute(Command::SetText {
            id,
            text: "whispering".into(),
        })
        .unwrap();
        assert_eq!(s.document.paragraph(id).unwrap().text, "(whispering)");

        s.execute(Command::SetText {
            id,
            text: "(quietly".into(),
        })
        .unwrap();
        assert_eq!(s.document.paragraph(id).unwrap().text, "(quietly)");

        s.execute(Command::Insert {
            after: Some(id),
            kind: Element::Parenthetical,
            text: "beat".into(),
        })
        .unwrap();
        let id2 = s.selected;
        assert_eq!(s.document.paragraph(id2).unwrap().text, "(beat)");

        // Splitting at the end of a parenthetical keeps the parenthetical wrapped and creates an empty Dialogue
        s.execute(Command::Split { id: id2, offset: 5 }).unwrap();
        assert_eq!(s.document.paragraph(id2).unwrap().text, "(beat)");
        let id3 = s.selected;
        assert_eq!(s.document.paragraph(id3).unwrap().kind, Element::Dialogue);
        assert_eq!(s.document.paragraph(id3).unwrap().text, "");
    }
}
