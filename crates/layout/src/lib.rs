//! Deterministic document pagination in typographic points, shared by screen and export.
use scrupulous_studio_doc::{Document, Element, Id, TextStyle};
use serde::Serialize;
mod book_type;
pub use book_type::book_text_width;
mod page_metrics;
mod revision_layout;
pub use page_metrics::{PageMetrics, PrintSettings, RunningTextMetrics};
use revision_layout::finish_revisions;
use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, OnceLock};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub const FONT_SIZE: f32 = 12.0;
pub const CHAR_WIDTH: f32 = 7.2;
pub const LINE_HEIGHT: f32 = 12.0;
const SCENE_OPENING_ACTION_KEEP_ROWS: usize = 5;

/// The 12 pt character advance used in formatted screenplay pages.
pub const SCREENPLAY_CHAR_WIDTH: f32 = 7.0;

/// Use the screenplay grid for screenplay pagination and the existing
/// manuscript estimates for other document kinds.
pub fn character_width(doc: &Document, font_size: f32) -> f32 {
    let width = if doc.kind.is_screenplay() {
        SCREENPLAY_CHAR_WIDTH
    } else if doc.kind.is_novel() {
        CHAR_WIDTH * 0.8
    } else {
        CHAR_WIDTH
    };
    width * font_size / FONT_SIZE
}

fn columns_for_width(doc: &Document, width: f32, font_size: f32) -> usize {
    let cell = character_width(doc, font_size);
    // The final Scrupulous Screenplay glyph still has its nominal width. The closer
    // screenplay grid only reduces the distance between glyph origins.
    let overhang = if doc.kind.is_screenplay() {
        CHAR_WIDTH * font_size / FONT_SIZE - cell
    } else {
        0.0
    };
    ((width - overhang) / cell).floor().max(1.0) as usize
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Line {
    pub source_start: usize,
    pub source_end: usize,
    pub revisions: Vec<Id>,
    /// Explicit text styles and revision styles. Empty means use the line style.
    pub runs: Vec<LineRun>,
    pub paragraph: Id,
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub style: TextStyle,
    pub font_size: f32,
    pub line_height: f32,
    pub revision: Option<Id>,
    pub generated: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LineRun {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<TextStyle>,
    pub revision: Option<Id>,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Page {
    pub label: String,
    /// Active chapter label for running heads in novels.
    pub chapter: String,
    pub revision: Option<Id>,
    pub number: usize,
    pub width: f32,
    pub height: f32,
    pub lines: Vec<Line>,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Layout {
    pub pages: Vec<Page>,
}
impl Layout {
    pub fn page_for(&self, id: Id) -> Option<usize> {
        self.pages
            .iter()
            .find(|p| p.lines.iter().any(|l| l.paragraph == id))
            .map(|p| p.number)
    }
}

/// Wraps at Unicode grapheme boundaries, including very long unbroken words.
pub fn wrap(text: &str, columns: usize) -> Vec<String> {
    wrap_with_slack(text, columns, 0)
}

/// Wraps at Unicode grapheme boundaries with optional slack tolerance for finishing words
/// (e.g. extending dialogue blocks by up to 2 characters if the word can fit on the line).
pub fn wrap_with_slack(text: &str, columns: usize, slack: usize) -> Vec<String> {
    wrap_with_slack_indented(text, columns, columns, slack)
}

/// Wraps at Unicode grapheme boundaries with separate column limits for the first line and
/// subsequent lines (used for first-line paragraph indentation in novel mode).
pub fn wrap_with_slack_indented(
    text: &str,
    first_columns: usize,
    rest_columns: usize,
    slack: usize,
) -> Vec<String> {
    wrap_rows(text, first_columns, rest_columns, slack, false)
}

fn wrap_rows(
    text: &str,
    first_columns: usize,
    rest_columns: usize,
    slack: usize,
    break_on_hyphens: bool,
) -> Vec<String> {
    let mut result = Vec::new();
    for source in text.split('\n') {
        let before_len = result.len();
        let mut row = String::new();
        let mut width = 0;
        let mut last_break = None;
        let graphemes: Vec<&str> = source.graphemes(true).collect();
        let mut i = 0;
        while i < graphemes.len() {
            let columns = if result.len() == before_len {
                first_columns.max(1)
            } else {
                rest_columns.max(1)
            };
            let g = graphemes[i];
            let gw = UnicodeWidthStr::width(g).max(1);
            let is_space = g.chars().all(char::is_whitespace);

            // If we have reached or exceeded the column limit and the next character is whitespace:
            if is_space && width >= columns && !row.is_empty() {
                result.push(row.trim_end().to_owned());
                row.clear();
                width = 0;
                last_break = None;
                i += 1;
                while i < graphemes.len() && graphemes[i].chars().all(char::is_whitespace) {
                    i += 1;
                }
                continue;
            }

            if width + gw > columns && !row.is_empty() {
                if break_on_hyphens && g == "-" && width == columns {
                    row.push_str(g);
                    result.push(std::mem::take(&mut row));
                    width = 0;
                    last_break = None;
                    i += 1;
                    while i < graphemes.len() && graphemes[i].chars().all(char::is_whitespace) {
                        i += 1;
                    }
                    continue;
                }
                let can_extend = if slack > 0 && !is_space {
                    let mut lookahead = i;
                    let mut word_width = 0;
                    while lookahead < graphemes.len()
                        && !graphemes[lookahead].chars().all(char::is_whitespace)
                    {
                        word_width += UnicodeWidthStr::width(graphemes[lookahead]).max(1);
                        lookahead += 1;
                    }
                    width + word_width <= columns + slack
                } else {
                    false
                };

                if !can_extend {
                    if let Some(pos) = last_break {
                        let remainder = row.get(pos..).unwrap_or_default().trim_start().to_owned();
                        result.push(row.get(..pos).unwrap_or_default().trim_end().to_owned());
                        row = remainder;
                        width = UnicodeWidthStr::width(row.as_str());
                    } else {
                        result.push(std::mem::take(&mut row));
                        width = 0;
                    }
                    last_break = None;
                    if is_space && row.is_empty() {
                        i += 1;
                        continue;
                    }
                }
            }

            if is_space {
                last_break = Some(row.len());
            }
            row.push_str(g);
            if break_on_hyphens && g == "-" {
                last_break = Some(row.len());
            }
            width += gw;
            i += 1;
        }
        if result.len() == before_len || !row.is_empty() {
            result.push(row);
        }
    }
    result
}

struct Builder {
    layout: Layout,
    width: f32,
    height: f32,
    metrics: PageMetrics,
    y: f32,
    number: usize,
    locks: Vec<(usize, usize, String)>,
    order: HashMap<Id, usize>,
    next_lock: usize,
    locked_base: Option<String>,
    overflow: usize,
    starting_page: usize,
    kinds: HashMap<Id, Element>,
}
impl Builder {
    fn new(width: f32, height: f32, doc: &Document, metrics: PageMetrics) -> Self {
        let order: HashMap<_, _> = doc
            .paragraphs
            .iter()
            .enumerate()
            .filter(|_| !doc.locked_pages.is_empty())
            .map(|(i, p)| (p.id, i))
            .collect();
        let kinds: HashMap<_, _> = doc
            .paragraphs
            .iter()
            .map(|p| (p.id, doc.element_format_ref(p).paginate_as))
            .collect();
        let mut this = Self {
            layout: Layout::default(),
            width,
            height,
            metrics,
            y: metrics.top_margin,
            number: 0,
            locks: doc
                .locked_pages
                .iter()
                .filter_map(|p| {
                    order
                        .get(&p.paragraph)
                        .map(|i| (*i, p.offset, p.label.clone()))
                })
                .collect(),
            order,
            next_lock: 0,
            locked_base: None,
            overflow: 0,
            starting_page: doc.header_footer.starting_page as usize,
            kinds,
        };
        this.next_page();
        this
    }
    fn next_page(&mut self) {
        self.start_page(true);
    }

    fn start_page(&mut self, move_orphans: bool) {
        let mut moved_lines = Vec::new();
        if move_orphans && let Some(page) = self.layout.pages.last_mut() {
            let non_gen: Vec<&Line> = page.lines.iter().filter(|l| !l.generated).collect();
            if let Some(last_line) = non_gen.last()
                && last_line.y > self.metrics.top_margin
            {
                let last_kind = self.kinds.get(&last_line.paragraph).copied();
                let mut orphan_paras = Vec::new();
                if matches!(
                    last_kind,
                    Some(Element::SceneHeading | Element::Shot | Element::Character)
                ) {
                    orphan_paras.push(last_line.paragraph);
                } else if last_kind == Some(Element::Parenthetical) {
                    orphan_paras.push(last_line.paragraph);
                    let non_gen_rev: Vec<&Line> = non_gen.iter().copied().rev().collect();
                    for l in non_gen_rev.iter().skip(1) {
                        let k = self.kinds.get(&l.paragraph).copied();
                        if k == Some(Element::Parenthetical) {
                            orphan_paras.push(l.paragraph);
                        } else if k == Some(Element::Character) {
                            orphan_paras.push(l.paragraph);
                            break;
                        } else {
                            break;
                        }
                    }
                }

                if !orphan_paras.is_empty() {
                    let orphan_set: std::collections::BTreeSet<Id> =
                        orphan_paras.into_iter().collect();
                    let mut idx = 0;
                    while idx < page.lines.len() {
                        if orphan_set.contains(&page.lines[idx].paragraph) {
                            moved_lines.push(page.lines.remove(idx));
                        } else {
                            idx += 1;
                        }
                    }
                }
            }
        }

        self.number += 1;
        self.y = self.metrics.top_margin;
        let label = if let Some(base) = &self.locked_base {
            self.overflow += 1;
            let mut label = format!(
                "{}{}",
                base,
                scrupulous_studio_doc::letter_suffix(self.overflow)
            );
            while self.locks.iter().any(|(_, _, s)| s == &label) {
                self.overflow += 1;
                label = format!(
                    "{}{}",
                    base,
                    scrupulous_studio_doc::letter_suffix(self.overflow)
                );
            }
            label
        } else {
            self.starting_page
                .saturating_add(self.number - 1)
                .to_string()
        };
        self.layout.pages.push(Page {
            label,
            chapter: String::new(),
            revision: None,
            number: self.number,
            width: self.width,
            height: self.height,
            lines: Vec::new(),
        });

        if let Some(first) = moved_lines.iter().find(|line| !line.generated) {
            let shift = self.metrics.top_margin - first.y;
            for mut line in moved_lines {
                line.y += shift;
                if !line.generated {
                    self.y = self.y.max(line.y + line.line_height);
                }
                self.add(line);
            }
        }
    }
    fn begin(&mut self, paragraph: Id, offset: usize) {
        let at = (self.order.get(&paragraph).copied().unwrap_or(0), offset);
        while self
            .locks
            .get(self.next_lock)
            .is_some_and(|(i, p, _)| (*i, *p) <= at)
        {
            let label = self.locks[self.next_lock].2.clone();
            if self.next_lock == 0 && self.layout.pages.last().is_some_and(|p| p.lines.is_empty()) {
                if let Some(page) = self.layout.pages.last_mut() {
                    page.label = label.clone();
                }
                self.y = self.metrics.top_margin;
            } else {
                self.locked_base = None;
                self.next_page();
                if let Some(page) = self.layout.pages.last_mut() {
                    page.label = label.clone();
                }
            }
            self.locked_base = Some(label);
            self.overflow = 0;
            self.next_lock += 1;
        }
    }
    fn space(&self) -> usize {
        self.space_for(self.metrics.advance(LINE_HEIGHT))
    }
    fn space_for(&self, advance: f32) -> usize {
        ((self.height - self.metrics.bottom_margin - self.y) / advance)
            .floor()
            .max(0.0) as usize
    }
    fn add(&mut self, line: Line) {
        if let Some(p) = self.layout.pages.last_mut() {
            p.lines.push(line);
        }
    }
}

type SourceRow = (String, usize, usize);
type ReflowMeasurements = OnceLock<Vec<Option<(usize, usize)>>>;

struct PreparedText {
    rows: Vec<SourceRow>,
    sentence_cuts: Vec<usize>,
    sentence_groups: Vec<Range<usize>>,
    // A speech with no character cue uses different reflow slack from dialogue.
    reflow_rows: [ReflowMeasurements; 2],
}

#[derive(PartialEq, Eq)]
struct TextLayoutKey {
    columns: usize,
    first_columns: usize,
    uppercase: bool,
    omitted_heading: bool,
    dialogue: bool,
    screenplay: bool,
    sentences: bool,
    book: Option<(
        scrupulous_studio_doc::NovelFont,
        scrupulous_studio_doc::DisplayFontWeights,
        u32,
        TextStyle,
    )>,
    markup: scrupulous_studio_doc::markup::MarkupPreferences,
}

struct CachedText {
    source: String,
    key: TextLayoutKey,
    locks: Vec<usize>,
    prepared: Arc<PreparedText>,
    used: u64,
}

/// Reuses text wrapping and sentence analysis across pagination passes.
/// Inputs are compared directly, so callers may freely edit document properties,
/// restore snapshots, or replace the document without manually invalidating it.
#[derive(Default)]
pub struct PaginationCache {
    metrics: PageMetrics,
    print_settings: Option<(Arc<str>, PrintSettings)>,
    paragraphs: HashMap<Id, CachedText>,
    lock_offsets: HashMap<Id, Vec<usize>>,
    generation: u64,
}

impl PaginationCache {
    /// Metrics of the most recent pagination pass.
    pub fn metrics(&self) -> PageMetrics {
        self.metrics
    }

    pub fn paginate(&mut self, doc: &Document) -> Layout {
        let settings = if let Some(source) = &doc.fdx_source {
            let (_, settings) = match &mut self.print_settings {
                Some(entry) if Arc::ptr_eq(&entry.0, &source.xml) => entry,
                slot => slot.insert((
                    Arc::clone(&source.xml),
                    PrintSettings::from_fdx(&source.xml),
                )),
            };
            *settings
        } else {
            self.print_settings = None;
            PrintSettings::default()
        };
        self.paginate_with_metrics(doc, settings.page_metrics(doc))
    }

    fn paginate_with_metrics(&mut self, doc: &Document, metrics: PageMetrics) -> Layout {
        self.metrics = metrics;
        self.generation = self.generation.wrapping_add(1);
        self.lock_offsets.clear();
        for lock in &doc.locked_pages {
            self.lock_offsets
                .entry(lock.paragraph)
                .or_default()
                .push(lock.offset);
        }
        let layout = paginate_cached(doc, self);
        // Removed and unused paragraphs must not accumulate across documents.
        self.paragraphs
            .retain(|_, entry| entry.used == self.generation);
        if self.paragraphs.capacity() > self.paragraphs.len().saturating_mul(4).max(256) {
            self.paragraphs.shrink_to_fit();
        }
        if self.lock_offsets.capacity() > self.lock_offsets.len().saturating_mul(4).max(256) {
            self.lock_offsets.shrink_to_fit();
        }
        layout
    }

    fn prepare(
        &mut self,
        doc: &Document,
        p: &scrupulous_studio_doc::Paragraph,
        columns: usize,
        first_columns: usize,
    ) -> Arc<PreparedText> {
        let format = doc.element_format_ref(p);
        let key = TextLayoutKey {
            markup: doc.writer_preferences.markup,
            columns,
            first_columns,
            uppercase: format.uppercase,
            omitted_heading: p.omitted && p.kind == Element::SceneHeading,
            dialogue: format.paginate_as == Element::Dialogue,
            screenplay: doc.kind.is_screenplay(),
            book: doc.kind.is_novel().then_some((
                doc.writer_preferences.novel_font,
                doc.writer_preferences.novel_font_weights,
                format.font_size.to_bits(),
                doc.paragraph_style(p),
            )),
            sentences: self.metrics.break_at_sentences
                && matches!(format.paginate_as, Element::Dialogue | Element::Action),
        };
        let locks = self.lock_offsets.get(&p.id).map_or(&[][..], Vec::as_slice);
        if let Some(entry) = self.paragraphs.get_mut(&p.id)
            && entry.key == key
            && entry.source == p.text
            && entry.locks.as_slice() == locks
        {
            entry.used = self.generation;
            return Arc::clone(&entry.prepared);
        }
        let rows = source_rows_with_locks(doc, p, columns, first_columns, locks);
        let mut sentence_cuts = if key.sentences {
            sentence_cut_positions_with_semicolons(&p.text, key.screenplay)
        } else {
            Vec::new()
        };
        // Suppress semicolon cuts with only a tiny continuation. A shorter clause can
        // still break at a page edge when a meaningful continuation follows it.
        if key.screenplay {
            let mut previous_cut = 0;
            let source_len = p.text.chars().count();
            sentence_cuts.retain(|cut| {
                let clause_len = cut.saturating_sub(previous_cut);
                let is_semicolon = p.text.chars().nth(cut.saturating_sub(1)) == Some(';');
                let remaining_len = source_len.saturating_sub(*cut);
                let follows_sentence = previous_cut > 0
                    && p.text.chars().nth(previous_cut.saturating_sub(1)) != Some(';');
                previous_cut = *cut;
                !is_semicolon
                    || if key.dialogue {
                        remaining_len >= columns / 2
                    } else {
                        clause_len >= columns || (follows_sentence && remaining_len >= columns * 2)
                    }
            });
        }
        let sentence_groups = if key.sentences {
            sentence_groups_for_cuts(&rows, &sentence_cuts)
        } else {
            Vec::new()
        };
        let prepared = Arc::new(PreparedText {
            rows,
            sentence_cuts,
            sentence_groups,
            reflow_rows: Default::default(),
        });
        self.paragraphs.insert(
            p.id,
            CachedText {
                source: p.text.clone(),
                key,
                locks: locks.to_vec(),
                prepared: Arc::clone(&prepared),
                used: self.generation,
            },
        );
        prepared
    }
}

#[cfg(test)]
mod cache_tests;

pub fn paginate(doc: &Document) -> Layout {
    PaginationCache::default().paginate(doc)
}

pub fn paginate_with_metrics(doc: &Document, metrics: PageMetrics) -> Layout {
    PaginationCache::default().paginate_with_metrics(doc, metrics)
}

fn paginate_cached(doc: &Document, cache: &mut PaginationCache) -> Layout {
    let scene_labels = doc.scene_numbers();
    let numbers = &scene_labels;
    let (width, height) = doc.paper.size();
    let metrics = cache.metrics;
    let line_height = metrics.advance(LINE_HEIGHT);
    let mut b = Builder::new(width, height, doc, metrics);
    let mut omitted = false;
    let mut speaker: Option<(Id, String)> = None;
    let mut last_speaker_in_scene: Option<String> = None;
    let mut scene: Option<(Id, String)> = None;
    let continues = &doc.more_continues;
    let mut i = 0;
    while let Some(p) = doc.paragraphs.get(i) {
        if p.kind == Element::SceneHeading {
            omitted = p.omitted;
            scene = Some((p.id, scene_labels.get(&p.id).cloned().unwrap_or_default()));
            speaker = None;
            last_speaker_in_scene = None;
        }
        if omitted && p.kind != Element::SceneHeading {
            b.begin(p.id, 0);
            i += 1;
            continue;
        }
        b.begin(p.id, 0);
        if p.kind == Element::PageBreak {
            b.add(Line {
                paragraph: p.id,
                text: String::new(),
                x: 72.0,
                y: b.y,
                width: 0.0,
                style: scrupulous_studio_doc::TextStyle::default(),
                font_size: FONT_SIZE,
                line_height: 0.0,
                source_start: 0,
                source_end: 0,
                revisions: Vec::new(),
                runs: Vec::new(),
                revision: None,
                generated: false,
            });
            b.next_page();
            i += 1;
            continue;
        }
        if !p.kind.is_printed() || p.has_markup_directive() {
            i += 1;
            continue;
        }
        let format = doc.element_format_ref(p);
        let paginate_as = format.paginate_as;
        if format.start_new_page && b.y > metrics.top_margin {
            b.next_page();
        }
        let chapter_opening = doc.kind.is_novel()
            && format.name == "Chapter Title"
            && format.start_new_page
            && b.y == metrics.top_margin;
        if chapter_opening {
            // Chapter openings sit about one quarter of the way down a letter page.
            b.y += (b.height * 0.255 - metrics.top_margin).max(0.0);
        }
        if paginate_as == Element::SceneHeading {
            speaker = None;
            last_speaker_in_scene = None;
        }
        let mut continued_character = false;
        if paginate_as == Element::Character {
            let left_end = dialogue_end(doc, i);
            if let Some(right) = doc.paragraphs.get(left_end)
                && right.kind == Element::Character
                && right.dual
            {
                let end = dialogue_end(doc, left_end);
                add_dual(&mut b, doc, i, left_end, end, cache);
                i = end;
                speaker = None;
                last_speaker_in_scene = None;
                continue;
            }
            let name = display_map(doc, p).text.into_owned();
            continued_character = continues.automatic_character_continued
                && last_speaker_in_scene
                    .as_deref()
                    .is_some_and(|previous| same_character(previous, &name))
                && !has_continued_extension(&name, &continues.dialogue_continued_text);
            speaker = Some((p.id, name));
        } else if matches!(paginate_as, Element::Dialogue | Element::Parenthetical) {
            // Dialogue-like custom elements inherit the active speaker.
        } else {
            speaker = None;
        }
        let x = format.left * 72.0;
        let right = (format.right * 72.0).min(width - 18.0);
        let w = (right - x).max(18.0);
        let char_width = character_width(doc, format.font_size);
        let advance = metrics.advance(format.font_size * format.spacing);
        let columns = columns_for_width(doc, w, format.font_size);
        let first_indent = effective_first_line_indent(doc, p, &format);
        let first_columns = if first_indent.abs() > f32::EPSILON {
            columns_for_width(doc, (w - first_indent * 72.0).max(18.0), format.font_size)
        } else {
            columns
        };
        let prepared = cache.prepare(doc, p, columns, first_columns);
        // Only page-edge sentence reflow needs a private copy of the rows.
        let mut rows = Cow::Borrowed(prepared.rows.as_slice());
        let follows_chapter_heading = doc.kind.is_novel()
            && format.name == "First Paragraph"
            && doc.paragraphs[..i]
                .iter()
                .rev()
                .find(|p| p.kind.is_printed() && !p.omitted)
                .is_some_and(|p| {
                    matches!(doc.element_name(p), "Chapter Title" | "Chapter Subtitle")
                });
        let effective_space_before = if follows_chapter_heading {
            2.5
        } else if doc.kind.is_novel()
            && format.name == "Poetry / Verse"
            && i > 0
            && doc.element_name(&doc.paragraphs[i - 1]) == "Poetry / Verse"
        {
            0.0
        } else {
            format.space_before
        };
        let before = if chapter_opening {
            0.0
        } else if b.y > metrics.top_margin {
            metrics.advance(effective_space_before * format.font_size)
        } else {
            0.0
        };
        let flowing_speech = doc.kind.is_screenplay()
            && matches!(paginate_as, Element::Dialogue | Element::Parenthetical)
            && speaker.is_some();
        let follows_long_parenthetical = paginate_as == Element::Dialogue
            && doc.paragraphs[..i]
                .iter()
                .rev()
                .find(|paragraph| paragraph.kind.is_printed() && !paragraph.omitted)
                .is_some_and(|paragraph| {
                    doc.element_format_ref(paragraph).paginate_as == Element::Parenthetical
                        && paragraph_layout(doc, paragraph, cache).rows.len() == 2
                });
        let closing_dialogue_rows = if flowing_speech && paginate_as == Element::Parenthetical {
            closing_dialogue_rows(doc, i, cache)
        } else {
            0
        };
        let before_rows = (before / advance).ceil() as usize;
        let reserve = match paginate_as {
            Element::SceneHeading | Element::Shot => scene_heading_associated_rows(
                doc,
                i,
                cache,
                b.space_for(advance),
                rows.len().min(3) + before_rows,
            ),
            Element::Parenthetical if !flowing_speech => {
                parenthetical_associated_rows(doc, i, cache)
            }
            Element::Character => character_associated_rows(doc, i, cache),
            _ => 0,
        };
        let needed = match paginate_as {
            _ if flowing_speech => before_rows,
            Element::Action if doc.kind.is_screenplay() => {
                before_rows
                    + action_associated_rows(
                        doc,
                        i,
                        rows.len(),
                        advance,
                        columns,
                        cache,
                        b.space_for(advance),
                        before_rows,
                    )
            }
            Element::Action => before_rows,
            _ => rows.len().min(3) + reserve + before_rows,
        };
        if !flowing_speech && b.space_for(advance) < needed && b.y > metrics.top_margin {
            b.next_page();
        } else {
            b.y += before;
        }
        if p.kind == Element::SceneHeading && doc.show_scene_numbers {
            let number = numbers.get(&p.id).cloned().unwrap_or_default();
            let ns = &doc.scene_number_settings;
            let number_width = number.chars().count() as f32 * character_width(doc, FONT_SIZE);
            let locations = [
                ns.show_left.then_some(ns.left * 72.0),
                ns.show_right.then_some(
                    (ns.right * 72.0 - number_width)
                        .min(doc.revision_settings.mark_location * 72.0 - number_width - 12.0)
                        .max(
                            x + rows.first().map_or(0.0, |row| {
                                UnicodeWidthStr::width(row.0.as_str()) as f32 * char_width
                            }) + 7.0,
                        )
                        .min(width - 6.0 - number_width),
                ),
            ];
            for nx in locations.into_iter().flatten() {
                b.add(Line {
                    paragraph: p.id,
                    text: number.clone(),
                    x: nx,
                    y: b.y,
                    width: 30.0,
                    style: TextStyle::default(),
                    font_size: FONT_SIZE,
                    line_height,
                    source_start: 0,
                    source_end: 0,
                    revisions: Vec::new(),
                    runs: Vec::new(),
                    revision: None,
                    generated: true,
                });
            }
        }
        let sentence_cuts = &prepared.sentence_cuts;
        let scene_opening_action = paginate_as == Element::Action
            && doc.paragraphs[..i]
                .iter()
                .rev()
                .find(|paragraph| paragraph.kind.is_printed() && !paragraph.omitted)
                .is_some_and(|paragraph| {
                    matches!(
                        doc.element_format_ref(paragraph).paginate_as,
                        Element::SceneHeading | Element::Shot
                    )
                });
        let mut sentence_groups = Cow::Borrowed(prepared.sentence_groups.as_slice());
        let mut n = 0;
        while n < rows.len() {
            let (text, source_start, source_end) = rows[n].clone();
            b.begin(p.id, source_start);
            let dialogue = paginate_as == Element::Dialogue && speaker.is_some();
            let inline_more = dialogue && continues.dialogue_more && !flowing_speech;
            let sentence_rows = sentence_groups
                .get(sentence_groups.partition_point(|range| range.end <= n))
                .filter(|range| range.contains(&n))
                .cloned()
                .unwrap_or(n..n + 1);
            let at_sentence_start = n == sentence_rows.start;
            let sentence_len = sentence_rows.len();
            let ends_sentence = sentence_rows.end == n + 1;
            let available = b.space_for(advance);
            let page_capacity = metrics.rows(height, advance);
            let sentence_fits_page = sentence_len <= page_capacity;
            let continued_sentence = sentence_rows.end < rows.len();

            if available > 0
                && matches!(paginate_as, Element::Dialogue | Element::Action)
                && let Some(cut) = sentence_cuts
                    .get(sentence_cuts.partition_point(|cut| *cut <= source_start))
                    .copied()
                    .filter(|cut| *cut < source_end)
                && should_reflow_at_sentence(
                    doc,
                    p,
                    &text,
                    source_start,
                    cut,
                    &prepared,
                    columns,
                    page_capacity,
                    available,
                    dialogue,
                )
                && split_rows_at_sentence_boundary(doc, p, rows.to_mut(), n, cut, columns)
            {
                sentence_groups = Cow::Owned(sentence_groups_for_cuts(&rows, sentence_cuts));
                continue;
            }

            let break_before_sentence = metrics.break_at_sentences
                && at_sentence_start
                && matches!(paginate_as, Element::Dialogue | Element::Action)
                && b.y > metrics.top_margin
                && sentence_fits_page
                && (available < sentence_len
                    || (inline_more && continued_sentence && available < sentence_len + 1)
                    || (flowing_speech
                        && paginate_as == Element::Dialogue
                        && follows_long_parenthetical
                        && sentence_len == 1
                        && continued_sentence
                        && available < sentence_len + 1));
            if break_before_sentence {
                let marker_rows = usize::from(inline_more);
                if let Some((cut, split_row)) = page_edge_sentence_cut(
                    &rows,
                    sentence_cuts,
                    n,
                    available.saturating_sub(marker_rows),
                    scene_opening_action,
                ) && split_rows_at_sentence_boundary(
                    doc,
                    p,
                    rows.to_mut(),
                    split_row,
                    cut,
                    columns,
                ) {
                    sentence_groups = Cow::Owned(sentence_groups_for_cuts(&rows, sentence_cuts));
                    continue;
                }
            }
            let break_before_parenthetical = flowing_speech
                && paginate_as == Element::Parenthetical
                && n == 0
                && rows.len() + closing_dialogue_rows > available
                && rows.len() + closing_dialogue_rows <= page_capacity
                && b.y > metrics.top_margin;
            if available == 0
                || break_before_sentence
                || break_before_parenthetical
                || (flowing_speech
                    && paginate_as == Element::Dialogue
                    && continues.dialogue_more
                    && available == 1
                    && n + 1 < rows.len())
                || (inline_more && available == 1 && n + 1 < rows.len() && !ends_sentence)
            {
                let cue = speaker
                    .as_ref()
                    .and_then(|(id, name)| (dialogue || flowing_speech).then_some((*id, name)));
                let cue_x = cue
                    .and_then(|(id, _)| doc.paragraphs.iter().find(|p| p.id == id))
                    .map_or(252.0, |p| doc.element_format_ref(p).left * 72.0);
                if cue.is_some() && continues.dialogue_more {
                    b.add(marker_line(
                        p.id,
                        continues.dialogue_more_text.clone(),
                        cue_x,
                        b.y - if flowing_speech { 3.0 } else { 0.0 },
                        180.0,
                        line_height,
                    ));
                }
                if doc.kind.is_screenplay()
                    && let Some((scene_id, _scene_number)) = &scene
                    && continues.scene_bottom
                {
                    b.add(marker_line(
                        *scene_id,
                        continues.scene_bottom_text.clone(),
                        72.0,
                        b.y,
                        width - 144.0,
                        line_height,
                    ));
                }
                b.start_page(!flowing_speech);
                if doc.kind.is_screenplay()
                    && let Some((scene_id, scene_number)) = &scene
                    && continues.scene_top
                {
                    let text = if continues.scene_number && !scene_number.is_empty() {
                        format!("{} ({})", continues.scene_top_text, scene_number)
                    } else {
                        continues.scene_top_text.clone()
                    };
                    b.add(marker_line(
                        *scene_id,
                        text,
                        72.0,
                        b.y,
                        width - 144.0,
                        line_height,
                    ));
                    b.y += line_height;
                }
                if let Some((id, name)) = cue {
                    let top_text = continued_character_name(
                        name,
                        if continues.dialogue_continued {
                            &continues.dialogue_continued_text
                        } else {
                            ""
                        },
                    );
                    let in_margin = flowing_speech && metrics.top_margin >= line_height + 2.0;
                    b.add(marker_line(
                        id,
                        top_text,
                        cue_x,
                        if in_margin {
                            metrics.top_margin - line_height - 2.0
                        } else {
                            b.y
                        },
                        width - cue_x - 72.0,
                        line_height,
                    ));
                    if !in_margin {
                        b.y += line_height;
                    }
                }
            }
            let subtitle_start = if doc.kind.is_novel() && format.name == "Chapter Title" {
                let (_, subtitle) = doc.chapter_heading_parts(&p.text);
                subtitle
                    .and_then(|subtitle| p.text.rfind(subtitle))
                    .map(|byte| p.text[..byte].chars().count())
            } else {
                None
            };
            let subtitle_row = subtitle_start.is_some_and(|start| source_start >= start);
            if subtitle_row
                && n > 0
                && !rows
                    .get(n - 1)
                    .is_some_and(|row| subtitle_start.is_some_and(|start| row.1 >= start))
            {
                b.y += 35.0;
            }
            let first_indent = effective_first_line_indent(doc, p, &format);
            let is_first_line = n == 0
                && first_indent.abs() > f32::EPSILON
                && matches!(
                    format.alignment,
                    scrupulous_studio_doc::TitleAlignment::Left
                        | scrupulous_studio_doc::TitleAlignment::Justify
                );
            let row_x = if is_first_line {
                x + first_indent * 72.0
            } else {
                x
            };
            let row_w = if is_first_line {
                (w - first_indent * 72.0).max(18.0)
            } else {
                w
            };
            let tx = match format.alignment {
                scrupulous_studio_doc::TitleAlignment::Right => {
                    row_x + row_w - UnicodeWidthStr::width(text.as_str()) as f32 * char_width
                }
                scrupulous_studio_doc::TitleAlignment::Center => {
                    row_x
                        + (row_w - UnicodeWidthStr::width(text.as_str()) as f32 * char_width) / 2.0
                }
                _ => row_x,
            };
            let tx = if doc.kind.is_screenplay() {
                tx.round()
            } else {
                tx
            };
            let mut line = Line {
                paragraph: p.id,
                text: String::new(),
                x: tx,
                y: b.y,
                width: row_w,
                style: if subtitle_row {
                    TextStyle::default()
                } else {
                    doc.paragraph_style(p)
                },
                font_size: if subtitle_row { 16.0 } else { format.font_size },
                line_height: if subtitle_row {
                    metrics.advance(16.0)
                } else {
                    advance
                },
                source_start,
                source_end,
                revisions: Vec::new(),
                runs: Vec::new(),
                revision: p.revision,
                generated: false,
            };
            let words: Vec<_> = if format.alignment
                == scrupulous_studio_doc::TitleAlignment::Justify
                && n + 1 < rows.len()
            {
                text.split_whitespace().collect()
            } else {
                Vec::new()
            };
            if !doc.kind.is_novel()
                && format.alignment == scrupulous_studio_doc::TitleAlignment::Justify
                && n + 1 < rows.len()
                && words.len() > 1
            {
                let word_width = words
                    .iter()
                    .map(|word| UnicodeWidthStr::width(*word) as f32 * char_width)
                    .sum::<f32>();
                let gap = (w - word_width) / (words.len() - 1) as f32;
                let mut x = x;
                for word in words {
                    let mut part = line.clone();
                    part.text = word.into();
                    part.x = x;
                    part.width = UnicodeWidthStr::width(word) as f32 * char_width;
                    x += part.width + gap;
                    b.add(part);
                }
            } else {
                let continued_suffix = continued_character
                    && paginate_as == Element::Character
                    && n + 1 == rows.len()
                    && !continues.dialogue_continued_text.trim().is_empty();
                let suffix_x =
                    tx + (UnicodeWidthStr::width(text.trim_end()) + 1) as f32 * char_width;
                let line_y = b.y;
                line.text = text;
                b.add(line);
                if continued_suffix {
                    b.add(Line {
                        paragraph: p.id,
                        text: continues.dialogue_continued_text.trim().to_owned(),
                        x: suffix_x,
                        y: line_y - if doc.kind.is_screenplay() { 3.0 } else { 0.0 },
                        width: (x + w - suffix_x).max(18.0),
                        style: doc.paragraph_style(p),
                        font_size: format.font_size,
                        line_height: advance,
                        source_start: p.text.chars().count(),
                        source_end: p.text.chars().count(),
                        revisions: Vec::new(),
                        runs: Vec::new(),
                        revision: None,
                        generated: true,
                    });
                }
            }
            b.y += if subtitle_row {
                metrics.advance(16.0)
            } else {
                advance
            };
            n += 1;
        }
        if paginate_as == Element::Dialogue
            && !rows.is_empty()
            && let Some((_, name)) = &speaker
        {
            last_speaker_in_scene = Some(name.clone());
        }
        i += 1;
    }
    if let Some(p) = doc.paragraphs.last() {
        b.begin(p.id, p.text.chars().count());
    }
    finish_revisions(doc, &mut b.layout);
    if doc.kind.is_novel() {
        book_type::finish_book_pages(doc, &mut b.layout);
    }
    b.layout
}

fn marker_line(paragraph: Id, text: String, x: f32, y: f32, width: f32, line_height: f32) -> Line {
    Line {
        paragraph,
        text,
        x,
        y,
        width,
        style: TextStyle::default(),
        font_size: FONT_SIZE,
        line_height,
        source_start: 0,
        source_end: 0,
        revisions: Vec::new(),
        runs: Vec::new(),
        revision: None,
        generated: true,
    }
}

fn dialogue_end(doc: &Document, start: usize) -> usize {
    let mut end = start + 1;
    while doc
        .paragraphs
        .get(end)
        .is_some_and(|p| matches!(p.kind, Element::Dialogue | Element::Parenthetical))
    {
        end += 1;
    }
    end
}

fn same_character(left: &str, right: &str) -> bool {
    let identity = |name: &str| name.split('(').next().unwrap_or(name).trim().to_uppercase();
    identity(left) == identity(right)
}

fn has_continued_extension(name: &str, continued_text: &str) -> bool {
    let upper = name.trim_end().to_uppercase();
    let configured = continued_text.trim().to_uppercase();
    (!configured.is_empty() && upper.ends_with(&configured))
        || ["(CONT'D)", "(CONT’D)", "(CONTINUED)"]
            .iter()
            .any(|extension| upper.ends_with(extension))
}

fn continued_character_name(name: &str, continued_text: &str) -> String {
    let name = name.trim();
    let continued_text = continued_text.trim();
    if continued_text.is_empty() || has_continued_extension(name, continued_text) {
        name.to_owned()
    } else {
        format!("{name} {continued_text}")
    }
}

#[allow(clippy::too_many_arguments)]
fn action_associated_rows(
    doc: &Document,
    index: usize,
    rows: usize,
    advance: f32,
    columns: usize,
    cache: &mut PaginationCache,
    available_rows: usize,
    before_rows: usize,
) -> usize {
    let page_capacity = cache.metrics.rows(doc.paper.size().1, advance);
    let previous_paragraph = doc.paragraphs[..index]
        .iter()
        .rev()
        .find(|paragraph| paragraph.kind.is_printed() && !paragraph.omitted);
    let previous_paginate_as =
        previous_paragraph.map(|paragraph| doc.element_format_ref(paragraph).paginate_as);
    let follows_scene_marker = matches!(
        previous_paginate_as,
        Some(Element::SceneHeading | Element::Shot)
    );
    let follows_multirow_action = previous_paragraph.is_some_and(|paragraph| {
        previous_paginate_as == Some(Element::Action)
            && paragraph_layout(doc, paragraph, cache).rows.len() >= 2
    });
    let prepared = doc
        .paragraphs
        .get(index)
        .map(|paragraph| paragraph_layout(doc, paragraph, cache));
    let first_cut = prepared
        .as_ref()
        .and_then(|prepared| prepared.sentence_cuts.first())
        .copied();
    let source_len = doc
        .paragraphs
        .get(index)
        .map_or(0, |paragraph| paragraph.text.chars().count());
    let has_following_sentence = first_cut.is_some_and(|cut| cut < source_len);
    let first_sentence_chars = first_cut.unwrap_or(source_len);
    let opening_rows = if cache.metrics.break_at_sentences {
        let first_sentence_rows = prepared
            .as_ref()
            .map_or(2, |prepared| rows_through_sentence(prepared, 0).max(1));
        if first_sentence_rows > page_capacity {
            2
        } else if first_sentence_rows < rows {
            let exact_two_row_opening = follows_multirow_action
                && rows >= 4
                && first_sentence_rows == 2
                && first_sentence_chars >= columns
                && has_following_sentence
                && available_rows == before_rows + first_sentence_rows;
            // Keep a following row with the opening sentence, except at scene openings.
            let opening_fits_at_edge = available_rows <= before_rows + first_sentence_rows + 1
                && available_rows >= before_rows + first_sentence_rows;
            first_sentence_rows
                + usize::from(
                    !(follows_scene_marker || exact_two_row_opening || opening_fits_at_edge),
                )
        } else {
            rows.min(2)
        }
    } else {
        rows.min(2)
    };
    let Some(next) = doc.paragraphs.get(index + 1) else {
        return opening_rows;
    };
    let format = doc.element_format_ref(next);
    if format.paginate_as != Element::Transition || format.start_new_page {
        return opening_rows;
    }
    // A transition that finishes an action stays with it when both fit.
    let following_rows = paragraph_layout(doc, next, cache).rows.len();
    let height = format.font_size * (format.space_before + format.spacing * following_rows as f32);
    let together = rows + (cache.metrics.advance(height) / advance).ceil() as usize;
    if together <= cache.metrics.rows(doc.paper.size().1, advance) {
        together
    } else {
        opening_rows
    }
}

fn rows_through_sentence(prepared: &PreparedText, sentence: usize) -> usize {
    prepared
        .sentence_cuts
        .get(sentence)
        .map_or(prepared.rows.len(), |cut| {
            prepared.rows.partition_point(|row| row.1 < *cut)
        })
}

fn scene_heading_associated_rows(
    doc: &Document,
    heading: usize,
    cache: &mut PaginationCache,
    available_rows: usize,
    heading_rows: usize,
) -> usize {
    let mut index = heading + 1;
    while let Some(p) = doc.paragraphs.get(index) {
        if !p.kind.is_printed() || p.omitted {
            index += 1;
            continue;
        }
        let format = doc.element_format_ref(p);
        let advance = cache.metrics.advance(format.font_size * format.spacing);
        let before_rows = (cache
            .metrics
            .advance(format.space_before * format.font_size)
            / advance)
            .ceil() as usize;
        let prepared = paragraph_layout(doc, p, cache);
        let rows = &prepared.rows;
        let content_rows = match format.paginate_as {
            Element::Action => {
                let page_capacity = cache.metrics.rows(doc.paper.size().1, advance);
                let opening_rows = if cache.metrics.break_at_sentences {
                    rows_through_sentence(&prepared, 0).max(rows.len().min(2))
                } else {
                    rows.len().min(2)
                };
                let short_opening_action = rows.len() <= SCENE_OPENING_ACTION_KEEP_ROWS;
                let source_len = p.text.chars().count();
                let has_following_sentence = doc.kind.is_screenplay()
                    && prepared.sentence_cuts.iter().any(|cut| {
                        *cut < source_len
                            && p.text
                                .chars()
                                .nth(cut.saturating_sub(1))
                                .is_some_and(|ch| matches!(ch, '.' | '!' | '?'))
                    });
                if short_opening_action && has_following_sentence {
                    let opening_needed = heading_rows + before_rows + opening_rows.max(1);
                    let full_needed = heading_rows + before_rows + rows.len();
                    if opening_needed <= available_rows && available_rows < full_needed {
                        return before_rows + opening_rows.max(1);
                    }
                }
                // Keep a short opening action intact when it fits; otherwise keep
                // its scene heading with the first sentence when that sentence fits.
                let opening_rows = if short_opening_action {
                    rows.len()
                } else {
                    opening_rows
                };
                if opening_rows <= page_capacity {
                    opening_rows.max(1)
                } else {
                    2
                }
            }
            Element::Character => rows.len().min(3) + character_associated_rows(doc, index, cache),
            _ => rows.len().clamp(1, 2),
        };
        return before_rows + content_rows;
    }
    2
}

fn closing_dialogue_rows(
    doc: &Document,
    parenthetical: usize,
    cache: &mut PaginationCache,
) -> usize {
    let Some(speech) = doc.paragraphs.get(parenthetical + 1) else {
        return 0;
    };
    if doc.element_format_ref(speech).paginate_as != Element::Dialogue
        || doc.paragraphs.get(parenthetical + 2).is_some_and(|p| {
            matches!(
                doc.element_format_ref(p).paginate_as,
                Element::Parenthetical | Element::Dialogue
            )
        })
    {
        return 0;
    }
    usize::from(paragraph_layout(doc, speech, cache).rows.len() == 1)
}

fn parenthetical_associated_rows(
    doc: &Document,
    paren: usize,
    cache: &mut PaginationCache,
) -> usize {
    let mut index = paren + 1;
    while let Some(p) = doc.paragraphs.get(index) {
        if !p.kind.is_printed() || p.omitted {
            index += 1;
            continue;
        }
        let format = doc.element_format_ref(p);
        if format.paginate_as == Element::Parenthetical {
            index += 1;
            continue;
        }
        if format.paginate_as != Element::Dialogue {
            break;
        }
        let prepared = paragraph_layout(doc, p, cache);
        let rows = &prepared.rows;
        if rows.is_empty() {
            return 1;
        }
        if rows.len() == 1 {
            return 1;
        }
        let advance = cache.metrics.advance(format.font_size * format.spacing);
        let page_capacity = cache.metrics.rows(doc.paper.size().1, advance);
        let first_sentence_len = prepared.sentence_groups.first().map_or(1, Range::len);
        let needed = if first_sentence_len <= page_capacity {
            first_sentence_len.max(1)
        } else {
            2
        };
        let more_line = usize::from(doc.more_continues.dialogue_more && rows.len() > needed);
        return needed + more_line;
    }
    1
}

/// Keep the cue, leading parentheticals and opening speech together.
fn character_associated_rows(
    doc: &Document,
    character: usize,
    cache: &mut PaginationCache,
) -> usize {
    let screenplay = doc.kind.is_screenplay();
    let mut block_rows = 0;
    let mut opening_rows = None;
    let mut split_rows = 0;
    let mut index = character + 1;
    while let Some(p) = doc.paragraphs.get(index) {
        let kind = doc.element_format_ref(p).paginate_as;
        if !matches!(kind, Element::Dialogue | Element::Parenthetical) {
            break;
        }
        let prepared = paragraph_layout(doc, p, cache);
        let rows = prepared.rows.len();
        if kind == Element::Dialogue && opening_rows.is_none() {
            let first = if cache.metrics.break_at_sentences {
                rows_through_sentence(&prepared, 0).max(1)
            } else {
                rows.min(2)
            };
            opening_rows = Some(block_rows + first);
            split_rows = block_rows + first;
            // Starting a speech with a single line before a continuation leaves
            // a widow. Look for the next complete sentence or parenthetical.
            if screenplay && split_rows < 2 && rows > first {
                split_rows = if cache.metrics.break_at_sentences {
                    rows_through_sentence(&prepared, 1).max(2)
                } else {
                    rows.min(2)
                };
            }
        } else if screenplay && opening_rows.is_some() && split_rows < 2 {
            split_rows += if kind == Element::Dialogue && cache.metrics.break_at_sentences {
                rows_through_sentence(&prepared, 0).max(1)
            } else {
                rows
            };
        }
        block_rows += rows;
        index += 1;
    }
    let following_transition = screenplay
        && doc.paragraphs.get(index).is_some_and(|p| {
            doc.element_format_ref(p).paginate_as == Element::Transition
                && doc
                    .paragraphs
                    .get(index + 1)
                    .is_some_and(|next| doc.element_format_ref(next).paginate_as == Element::Action)
        });
    let Some(opening_rows) = opening_rows else {
        return block_rows.max(1) + 1;
    };
    let advance = cache.metrics.advance(LINE_HEIGHT);
    let capacity = cache.metrics.rows(doc.paper.size().1, advance);
    if screenplay {
        let associated_rows = if block_rows <= 3 {
            block_rows
        } else if split_rows >= capacity {
            opening_rows
        } else {
            split_rows
        };
        associated_rows + usize::from(following_transition)
    } else {
        let character_rows = doc
            .paragraphs
            .get(character)
            .map_or(1, |p| paragraph_layout(doc, p, cache).rows.len());
        if block_rows + character_rows <= capacity {
            block_rows
        } else {
            opening_rows.min(capacity.saturating_sub(character_rows + 1))
                + usize::from(doc.more_continues.dialogue_more && block_rows > opening_rows)
        }
    }
}

fn effective_first_line_indent(
    doc: &Document,
    p: &scrupulous_studio_doc::Paragraph,
    format: &scrupulous_studio_doc::ElementDefinition,
) -> f32 {
    let _ = (doc, p);
    format.first_line_indent
}

fn paragraph_layout(
    doc: &Document,
    p: &scrupulous_studio_doc::Paragraph,
    cache: &mut PaginationCache,
) -> Arc<PreparedText> {
    let (columns, first_columns) = paragraph_columns(doc, p);
    cache.prepare(doc, p, columns, first_columns)
}

/// Unicode scalar offsets at the end of each wrapped line, before pagination.
pub fn paragraph_line_ends(doc: &Document, p: &scrupulous_studio_doc::Paragraph) -> Vec<usize> {
    let (columns, first_columns) = paragraph_columns(doc, p);
    source_rows_with_locks(doc, p, columns, first_columns, &[])
        .into_iter()
        .map(|(_, _, end)| end)
        .collect()
}

fn paragraph_columns(doc: &Document, p: &scrupulous_studio_doc::Paragraph) -> (usize, usize) {
    let format = doc.element_format_ref(p);
    let (page_width, _) = doc.paper.size();
    let x = format.left * 72.0;
    let right = (format.right * 72.0).min(page_width - 18.0);
    let w = (right - x).max(18.0);
    let columns = columns_for_width(doc, w, format.font_size);
    let first_indent = effective_first_line_indent(doc, p, &format);
    let first_columns = if first_indent.abs() > f32::EPSILON {
        columns_for_width(doc, (w - first_indent * 72.0).max(18.0), format.font_size)
    } else {
        columns
    };
    (columns, first_columns)
}

/// Return the wrapped row range for each sentence, allowing page breaks only
/// between sentences whenever a complete sentence fits on one page.
#[cfg(test)]
fn dialogue_sentence_groups(text: &str, rows: &[(String, usize, usize)]) -> Vec<Range<usize>> {
    sentence_groups_for_cuts(rows, &sentence_cut_positions(text))
}

fn sentence_groups_for_cuts(rows: &[SourceRow], cuts: &[usize]) -> Vec<Range<usize>> {
    if rows.is_empty() {
        return Vec::new();
    }
    // Display lengths can differ from source lengths after uppercasing Unicode.
    // Prefix maxima preserve the overlap test without rescanning every row per sentence.
    let mut display_end = 0;
    let display_ends: Vec<_> = rows
        .iter()
        .map(|row| {
            display_end = display_end.max(row.1 + row.0.chars().count());
            display_end
        })
        .collect();
    let mut groups = Vec::new();
    let mut start = 0;
    for &cut in cuts {
        let before = rows.partition_point(|row| row.1 < cut);
        if before > 0 && display_ends[before - 1] > cut {
            continue;
        }
        let at = rows.partition_point(|row| row.2 < cut).max(start);
        let end = rows
            .get(at)
            .filter(|row| row.1 < cut)
            .map_or(rows.len(), |_| at + 1);
        if end > start {
            groups.push(start..end);
            start = end;
        }
    }
    if start < rows.len() {
        groups.push(start..rows.len());
    }
    groups
}

/// Returns Unicode scalar offsets after sentence punctuation and closing quotes.
/// The end of the text is always included.
pub fn sentence_cut_positions(text: &str) -> Vec<usize> {
    sentence_cut_positions_with_semicolons(text, false)
}

fn sentence_cut_positions_with_semicolons(text: &str, semicolons: bool) -> Vec<usize> {
    let chars: Vec<_> = text.chars().collect();
    let mut cuts = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if matches!(chars[index], '.' | '!' | '?') || (semicolons && chars[index] == ';') {
            let mut end = index + 1;
            while end < chars.len()
                && matches!(chars[end], '\'' | '"' | '’' | '”' | ')' | ']' | '}')
            {
                end += 1;
            }
            if (end == chars.len() || chars[end].is_whitespace())
                && is_sentence_ending(&chars, index)
            {
                cuts.push(end);
            }
            index = end;
        } else {
            index += 1;
        }
    }
    if cuts.last().copied() != Some(chars.len()) {
        cuts.push(chars.len());
    }
    cuts
}

/// Find a sentence boundary that fits in the remaining rows of this page.
/// A boundary often falls inside a wrapped row. Splitting there avoids sending an
/// entire multi-sentence action paragraph to the next page when its opening sentences fit.
/// Scene-opening action prefers the first fitting boundary to keep its opening sentence with
/// the heading and let later sentences continue on the next page.
fn page_edge_sentence_cut(
    rows: &[SourceRow],
    cuts: &[usize],
    first_row: usize,
    available: usize,
    prefer_first_boundary: bool,
) -> Option<(usize, usize)> {
    if available == 0 {
        return None;
    }
    let first_source = rows.get(first_row)?.1;
    let mut candidate = None;
    for cut in cuts.iter().copied().filter(|cut| *cut > first_source) {
        let split_row = rows.partition_point(|row| row.2 <= cut);
        let Some((_, row_start, row_end)) = rows.get(split_row) else {
            continue;
        };
        if !(*row_start < cut && cut < *row_end) {
            continue;
        }
        let rows_to_cut = split_row.saturating_sub(first_row) + 1;
        if rows_to_cut <= available {
            candidate = Some((cut, split_row));
            if prefer_first_boundary {
                return candidate;
            }
        }
    }
    candidate
}

fn displayed_source_span(
    doc: &Document,
    p: &scrupulous_studio_doc::Paragraph,
    start: usize,
    end: usize,
) -> String {
    let dm = display_map(doc, p);
    let chars: Vec<_> = dm.text.chars().collect();
    let display_start = dm.display_pos(start).min(chars.len());
    let display_end = dm.display_pos(end).min(chars.len());
    chars[display_start..display_end].iter().collect()
}

#[allow(clippy::too_many_arguments)]
fn should_reflow_at_sentence(
    doc: &Document,
    p: &scrupulous_studio_doc::Paragraph,
    row: &str,
    row_source_start: usize,
    cut: usize,
    prepared: &PreparedText,
    columns: usize,
    page_capacity: usize,
    available: usize,
    dialogue: bool,
) -> bool {
    let index = prepared
        .rows
        .partition_point(|(_, start, _)| *start < row_source_start);
    let original_row = prepared
        .rows
        .get(index)
        .filter(|(text, start, _)| *start == row_source_start && text == row)
        .map(|_| index);
    let counts = if let Some(index) = original_row {
        prepared.reflow_rows[usize::from(dialogue)].get_or_init(|| {
            prepared
                .rows
                .iter()
                .map(|(text, start, end)| {
                    prepared
                        .sentence_cuts
                        .iter()
                        .copied()
                        .find(|cut| *cut > *start && *cut < *end)
                        .and_then(|cut| {
                            sentence_reflow_rows(
                                doc,
                                p,
                                text,
                                *start,
                                cut,
                                &prepared.sentence_cuts,
                                columns,
                                dialogue,
                            )
                        })
                })
                .collect()
        })[index]
    } else {
        // Rows changed by page-edge reflow are private to this pagination pass.
        sentence_reflow_rows(
            doc,
            p,
            row,
            row_source_start,
            cut,
            &prepared.sentence_cuts,
            columns,
            dialogue,
        )
    };
    let Some((combined_rows, sentence_rows)) = counts else {
        return false;
    };
    let marker_rows =
        usize::from(dialogue && doc.more_continues.dialogue_more && !doc.kind.is_screenplay());
    available > marker_rows
        && combined_rows + marker_rows > available
        && sentence_rows <= page_capacity
}

#[allow(clippy::too_many_arguments)]
fn sentence_reflow_rows(
    doc: &Document,
    p: &scrupulous_studio_doc::Paragraph,
    row: &str,
    row_source_start: usize,
    cut: usize,
    sentence_cuts: &[usize],
    columns: usize,
    dialogue: bool,
) -> Option<(usize, usize)> {
    let sentence_end = sentence_cuts
        .iter()
        .copied()
        .find(|candidate| *candidate > cut)
        .unwrap_or_else(|| p.text.chars().count());
    let row_chars: Vec<_> = row.chars().collect();
    let dm = display_map(doc, p);
    let display_start = dm.display_pos(row_source_start);
    let display_cut = dm.display_pos(cut);
    let row_cut = display_cut.saturating_sub(display_start);
    if row_cut == 0 || row_cut >= row_chars.len() {
        return None;
    }
    let prefix: String = row_chars[..row_cut].iter().collect();
    let next_sentence = displayed_source_span(doc, p, cut, sentence_end);
    let next_sentence = next_sentence.trim_start();
    if next_sentence.is_empty() {
        return None;
    }
    let mut combined = prefix.trim_end().to_owned();
    if !combined.is_empty() {
        combined.push(' ');
    }
    combined.push_str(next_sentence);
    let screenplay = doc.kind.is_screenplay();
    let slack = if dialogue && !screenplay { 2 } else { 0 };
    let combined_rows = wrap_rows(&combined, columns, columns, slack, screenplay).len();
    let sentence_rows = wrap_rows(next_sentence, columns, columns, slack, screenplay).len();
    Some((combined_rows, sentence_rows))
}

fn split_rows_at_sentence_boundary(
    doc: &Document,
    p: &scrupulous_studio_doc::Paragraph,
    rows: &mut Vec<(String, usize, usize)>,
    row_index: usize,
    cut: usize,
    columns: usize,
) -> bool {
    let (row_text, row_start, row_end) = &rows[row_index];
    if !(row_start < &cut && &cut < row_end) {
        return false;
    }
    let dm = display_map(doc, p);
    let display_start = dm.display_pos(*row_start);
    let display_cut = dm.display_pos(cut);
    let split_at = display_cut.saturating_sub(display_start);
    let row_chars: Vec<_> = row_text.chars().collect();
    if split_at == 0 || split_at >= row_chars.len() {
        return false;
    }
    let prefix: String = row_chars[..split_at].iter().collect();
    if prefix.is_empty() {
        return false;
    }

    let source_chars: Vec<_> = p.text.chars().collect();
    let segment_end = doc
        .locked_pages
        .iter()
        .filter(|lock| lock.paragraph == p.id && lock.offset > cut)
        .map(|lock| lock.offset)
        .min()
        .unwrap_or(source_chars.len());
    let suffix_start = source_chars
        .iter()
        .enumerate()
        .skip(cut)
        .take(segment_end.saturating_sub(cut))
        .find(|(_, c)| !c.is_whitespace())
        .map_or(segment_end, |(index, _)| index);
    if suffix_start >= segment_end {
        return false;
    }
    let mut remainder = p.clone();
    remainder.id = Id::MAX;
    remainder.text = source_chars[suffix_start..segment_end].iter().collect();
    let mut suffix_rows = source_rows(doc, &remainder, columns, columns);
    for (_, start, end) in &mut suffix_rows {
        *start += suffix_start;
        *end += suffix_start;
    }
    let mut replacement = vec![(prefix, *row_start, cut)];
    replacement.extend(suffix_rows);
    let keep_from = rows
        .iter()
        .enumerate()
        .skip(row_index + 1)
        .find(|(_, row)| row.1 >= segment_end)
        .map_or(rows.len(), |(index, _)| index);
    rows.splice(row_index..keep_from, replacement);
    true
}

/// Periods in common abbreviations, initials, and decimal numbers do not end
/// a sentence. Standard pagination treats these as part of the same sentence when
/// offering sentence-aware page breaks.
fn is_sentence_ending(chars: &[char], punctuation: usize) -> bool {
    if chars[punctuation] != '.' {
        return true;
    }
    if punctuation > 0
        && punctuation + 1 < chars.len()
        && chars[punctuation - 1].is_ascii_digit()
        && chars[punctuation + 1].is_ascii_digit()
    {
        return false;
    }
    if punctuation > 0 && chars[punctuation - 1] == '.' {
        return true;
    }

    let start = chars[..punctuation]
        .iter()
        .rposition(|c| c.is_whitespace())
        .map_or(0, |at| at + 1);
    let token: String = chars[start..punctuation].iter().collect();
    let token = token.trim_matches(|c: char| matches!(c, '(' | '[' | '{' | '"' | '\''));
    if token.len() == 1 && token.chars().all(char::is_alphabetic) {
        return false;
    }
    let initialism_parts: Vec<_> = token.split('.').filter(|part| !part.is_empty()).collect();
    if initialism_parts.len() >= 2
        && initialism_parts
            .iter()
            .all(|part| part.len() == 1 && part.chars().all(char::is_alphabetic))
    {
        return false;
    }
    !matches!(
        token.to_ascii_lowercase().as_str(),
        "mr" | "mrs" | "ms" | "dr" | "prof" | "sr" | "jr" | "st" | "vs" | "etc" | "e.g" | "i.e"
    )
}

fn add_dual(
    b: &mut Builder,
    doc: &Document,
    start: usize,
    right: usize,
    end: usize,
    cache: &mut PaginationCache,
) {
    let mut columns: [Vec<Line>; 2] = [Vec::new(), Vec::new()];
    let column_width = (b.width - 180.0 - 18.0) / 2.0;
    for (c, range) in [start..right, right..end].into_iter().enumerate() {
        for p in doc.paragraphs.get(range).unwrap_or_default() {
            let format = doc.element_format_ref(p);
            let indent = if p.kind == Element::Character {
                42.0
            } else if p.kind == Element::Parenthetical {
                24.0
            } else {
                0.0
            };
            let w = column_width - indent;
            let cols = columns_for_width(doc, w, format.font_size);
            let prepared = cache.prepare(doc, p, cols, cols);
            for (text, source_start, source_end) in &prepared.rows {
                columns[c].push(Line {
                    paragraph: p.id,
                    text: text.clone(),
                    x: 108.0 + c as f32 * (column_width + 18.0) + indent,
                    y: 0.0,
                    width: w,
                    style: doc.paragraph_style(p),
                    font_size: format.font_size,
                    line_height: b.metrics.advance(format.font_size * format.spacing),
                    source_start: *source_start,
                    source_end: *source_end,
                    revisions: Vec::new(),
                    runs: Vec::new(),
                    revision: p.revision,
                    generated: false,
                });
            }
        }
    }
    let rows = columns.iter().map(Vec::len).max().unwrap_or(0);
    if b.space() < rows.min(4) + 1 && b.y > b.metrics.top_margin {
        b.next_page();
    } else if b.y > b.metrics.top_margin {
        b.y += b.metrics.advance(LINE_HEIGHT);
    }
    let mut columns = columns.map(Vec::into_iter);
    for _ in 0..rows {
        let advance = columns
            .iter()
            .filter_map(|col| col.as_slice().first())
            .map(|line| line.line_height)
            .fold(0.5_f32, f32::max);
        if b.space_for(advance) == 0 {
            b.next_page();
        }
        for col in &mut columns {
            if let Some(mut line) = col.next() {
                b.begin(line.paragraph, line.source_start);
                line.y = b.y;
                b.add(line);
            }
        }
        b.y += advance;
    }
}

/// Uppercasing may expand a scalar (ß -> SS). Keep an explicit display-to-source map.
struct DisplayMap<'a> {
    text: std::borrow::Cow<'a, str>,
    map: Option<Vec<usize>>,
    styles: Option<Vec<TextStyle>>,
}

impl<'a> DisplayMap<'a> {
    #[inline]
    fn source_at(&self, display_idx: usize, len: usize) -> usize {
        match &self.map {
            Some(m) => m.get(display_idx).copied().unwrap_or(len),
            None => display_idx.min(len),
        }
    }

    #[inline]
    fn display_pos(&self, source_offset: usize) -> usize {
        match &self.map {
            Some(m) => m.partition_point(|&source| source < source_offset),
            None => source_offset,
        }
    }
}

fn display_map<'a>(doc: &Document, p: &'a scrupulous_studio_doc::Paragraph) -> DisplayMap<'a> {
    if p.omitted && p.kind == Element::SceneHeading {
        return normalize_display_map(
            doc,
            p,
            DisplayMap {
                text: std::borrow::Cow::Borrowed("OMITTED"),
                map: Some(vec![0; 7]),
                styles: None,
            },
        );
    }
    let uppercase = doc.element_format_ref(p).uppercase;
    if scrupulous_studio_doc::emphasis::may_contain(&p.text) {
        let chars =
            scrupulous_studio_doc::emphasis::display_chars(&p.text, doc.writer_preferences.markup);
        if chars.len() != p.text.chars().count() {
            let mut text = String::with_capacity(p.text.len());
            let mut map = Vec::with_capacity(chars.len());
            let mut styles = Vec::with_capacity(chars.len());
            for item in chars {
                if uppercase {
                    for letter in item.character.to_uppercase() {
                        text.push(letter);
                        map.push(item.source);
                        styles.push(item.style);
                    }
                } else {
                    text.push(item.character);
                    map.push(item.source);
                    styles.push(item.style);
                }
            }
            return normalize_display_map(
                doc,
                p,
                DisplayMap {
                    text: std::borrow::Cow::Owned(text),
                    map: Some(map),
                    styles: Some(styles),
                },
            );
        }
    }
    if !uppercase || (p.text.is_ascii() && !p.text.bytes().any(|c| c.is_ascii_lowercase())) {
        return normalize_display_map(
            doc,
            p,
            DisplayMap {
                text: std::borrow::Cow::Borrowed(&p.text),
                map: None,
                styles: None,
            },
        );
    }
    let mut text = String::with_capacity(p.text.len());
    let mut map = Vec::with_capacity(p.text.len());
    for (i, c) in p.text.chars().enumerate() {
        for u in c.to_uppercase() {
            map.push(i);
            text.push(u);
        }
    }
    normalize_display_map(
        doc,
        p,
        DisplayMap {
            text: std::borrow::Cow::Owned(text),
            map: Some(map),
            styles: None,
        },
    )
}

fn normalize_display_map<'a>(
    doc: &Document,
    paragraph: &scrupulous_studio_doc::Paragraph,
    display: DisplayMap<'a>,
) -> DisplayMap<'a> {
    let source = display.text.as_ref();
    if !doc.kind.is_screenplay()
        || !source.contains("  ")
        || (source.starts_with('|') && source.ends_with('|'))
        || (doc.writer_preferences.markup.term_lists
            && scrupulous_studio_doc::markup::term_separator(&paragraph.text).is_some())
    {
        return display;
    }

    let source_len = paragraph.text.chars().count();
    let original_styles = display.styles.clone();
    let mut text = String::with_capacity(source.len());
    let mut map = Vec::with_capacity(source.chars().count());
    let mut styles = original_styles
        .as_ref()
        .map(|_| Vec::with_capacity(source.chars().count()));
    let mut previous_space = false;
    for (display_index, character) in source.chars().enumerate() {
        if character == ' ' && previous_space {
            continue;
        }
        text.push(character);
        map.push(display.source_at(display_index, source_len));
        if let (Some(source_styles), Some(styles)) = (&original_styles, &mut styles)
            && let Some(style) = source_styles.get(display_index)
        {
            styles.push(*style);
        }
        previous_space = character == ' ';
    }
    DisplayMap {
        text: std::borrow::Cow::Owned(text),
        map: Some(map),
        styles,
    }
}

fn source_rows(
    doc: &Document,
    p: &scrupulous_studio_doc::Paragraph,
    columns: usize,
    first_columns: usize,
) -> Vec<(String, usize, usize)> {
    let locks: Vec<_> = doc
        .locked_pages
        .iter()
        .filter(|lock| lock.paragraph == p.id)
        .map(|lock| lock.offset)
        .collect();
    source_rows_with_locks(doc, p, columns, first_columns, &locks)
}

fn source_rows_with_locks(
    doc: &Document,
    p: &scrupulous_studio_doc::Paragraph,
    columns: usize,
    first_columns: usize,
    locks: &[usize],
) -> Vec<SourceRow> {
    let screenplay = doc.kind.is_screenplay();
    let slack = if !screenplay && doc.element_format_ref(p).paginate_as == Element::Dialogue {
        2
    } else {
        0
    };
    let dm = display_map(doc, p);
    let text = dm.text.as_ref();
    let len = p.text.chars().count();
    let mut cuts: Vec<_> = locks
        .iter()
        .copied()
        .filter(|offset| *offset > 0 && *offset < len)
        .map(|offset| dm.display_pos(offset))
        .collect();

    if doc.kind.is_novel()
        && cuts.is_empty()
        && doc.element_name(p) == "Chapter Title"
        && text == p.text
    {
        let (label, subtitle) = doc.chapter_heading_parts(text);
        if let Some(subtitle) = subtitle {
            let format = doc.element_format_ref(p);
            let width = (format.right - format.left) * 72.0;
            let mut rows = Vec::new();
            for (part, size, style) in [
                (label, format.font_size, doc.paragraph_style(p)),
                (subtitle, 16.0, TextStyle::default()),
            ] {
                let Some(byte) = (if part == label {
                    text.find(part)
                } else {
                    text.rfind(part)
                }) else {
                    continue;
                };
                let offset = text[..byte].chars().count();
                let mut cursor = 0;
                for line in wrap_book_rows(doc, part, width, width, size, style, false) {
                    let found = part[cursor..].find(&line).unwrap_or(0) + cursor;
                    let start = offset + part[..found].chars().count();
                    let end = start + line.chars().count();
                    rows.push((line, dm.source_at(start, len), dm.source_at(end, len)));
                    cursor = found + rows.last().map_or(0, |row| row.0.len());
                }
            }
            return rows;
        }
    }

    let wrap_display = |text: &str, first: usize, rest: usize| {
        if doc.kind.is_novel() {
            let format = doc.element_format_ref(p);
            let cell = character_width(doc, format.font_size);
            wrap_book_rows(
                doc,
                text,
                first as f32 * cell,
                rest as f32 * cell,
                format.font_size,
                doc.paragraph_style(p),
                format.name == "First Paragraph",
            )
        } else {
            wrap_rows(text, first, rest, slack, screenplay)
        }
    };

    // Most screenplay paragraphs are single-line and have no locked-page split.
    // Wrap them directly from the display string instead of materializing a Vec<char>
    // and a second String for the entire paragraph on every reflow.
    if cuts.is_empty() && !text.contains('\n') {
        let mut rows = Vec::new();
        let mut byte_cursor = 0;
        let mut display_cursor = 0;
        for line in wrap_display(text, first_columns, columns) {
            let found = text
                .get(byte_cursor..)
                .and_then(|remaining| remaining.find(&line))
                .unwrap_or(0)
                + byte_cursor;
            let start = display_cursor
                + text
                    .get(byte_cursor..found)
                    .unwrap_or_default()
                    .chars()
                    .count();
            let end = start + line.chars().count();
            rows.push((line, dm.source_at(start, len), dm.source_at(end, len)));
            display_cursor = end;
            byte_cursor = found + rows.last().map_or(0, |row| row.0.len());
        }
        return rows;
    }

    let chars: Vec<_> = text.chars().collect();
    cuts.iter_mut()
        .for_each(|cut| *cut = (*cut).min(chars.len()));
    cuts.push(chars.len());
    cuts.sort_unstable();
    cuts.dedup();
    let mut rows = Vec::new();
    let mut chunk_start = 0;
    for stop in cuts {
        let chunk: String = chars[chunk_start..stop].iter().collect();
        let mut cursor = 0;
        let mut chunk_char_offset = 0;
        let chunk_first_cols = if chunk_start == 0 {
            first_columns
        } else {
            columns
        };
        for line in wrap_display(&chunk, chunk_first_cols, columns) {
            let found = chunk[cursor..].find(&line).unwrap_or(0) + cursor;
            chunk_char_offset += chunk[cursor..found].chars().count();
            let start = chunk_start + chunk_char_offset;
            let line_chars = line.chars().count();
            let end = start + line_chars;
            rows.push((line, dm.source_at(start, len), dm.source_at(end, len)));
            chunk_char_offset += line_chars;
            cursor = found + rows.last().map_or(0, |r| r.0.len());
        }
        chunk_start = stop;
    }
    rows
}

/// Wrap proportional text at word boundaries, splitting only oversized words.
fn wrap_book_rows(
    doc: &Document,
    text: &str,
    first: f32,
    rest: f32,
    size: f32,
    style: TextStyle,
    small_caps_first: bool,
) -> Vec<String> {
    let mut rows = Vec::new();
    for source in text.split('\n') {
        let start_count = rows.len();
        let mut row = String::new();
        let mut width = 0.0;
        let mut last_break = None;
        for grapheme in source.graphemes(true) {
            let limit = if rows.len() == start_count {
                first
            } else {
                rest
            };
            let measure = |text: &str, first_line: bool| {
                if small_caps_first && first_line {
                    text.chars()
                        .map(|ch| {
                            if ch.is_lowercase() {
                                book_text_width(
                                    doc,
                                    &ch.to_uppercase().collect::<String>(),
                                    size * 0.8,
                                    style,
                                )
                            } else {
                                book_text_width(doc, &ch.to_string(), size, style)
                            }
                        })
                        .sum()
                } else {
                    book_text_width(doc, text, size, style)
                }
            };
            let mut advance = measure(grapheme, rows.len() == start_count);
            if width + advance > limit && !row.is_empty() {
                if let Some(at) = last_break.take() {
                    let remainder = row[at..].trim_start().to_owned();
                    rows.push(row[..at].trim_end().to_owned());
                    row = remainder;
                    width = measure(&row, rows.len() == start_count);
                } else {
                    rows.push(std::mem::take(&mut row));
                    width = 0.0;
                }
                if row.is_empty() && grapheme.chars().all(char::is_whitespace) {
                    continue;
                }
                advance = measure(grapheme, rows.len() == start_count);
            }
            if grapheme.chars().all(char::is_whitespace) {
                last_break = Some(row.len());
            }
            row.push_str(grapheme);
            width += advance;
        }
        if rows.len() == start_count || !row.is_empty() {
            rows.push(row);
        }
    }
    rows
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default, clippy::unwrap_used)]
mod tests {
    use super::*;
    use scrupulous_studio_doc::Paragraph;
    #[test]
    fn unicode_and_long_words_wrap_without_loss() {
        for s in ["a".repeat(99), "漢字".repeat(30), "👩🏽‍🚀".repeat(30)] {
            let rows = wrap(&s, 20);
            assert_eq!(rows.concat(), s);
            assert!(
                rows.iter()
                    .all(|l| UnicodeWidthStr::width(l.as_str()) <= 20)
            );
        }
    }
    #[test]
    fn long_dialogue_has_continuations_and_stays_on_paper() {
        let mut d = Document::default();
        d.paragraphs = vec![
            Paragraph::new(1, Element::Character, "MIRA"),
            Paragraph::new(2, Element::Dialogue, "Some words to say. ".repeat(300)),
        ];
        let l = paginate(&d);
        assert!(l.pages.len() > 1);
        assert!(
            l.pages
                .iter()
                .flat_map(|p| &p.lines)
                .any(|l| l.text == "(MORE)")
        );
        assert!(
            l.pages
                .iter()
                .flat_map(|p| &p.lines)
                .any(|line| { line.generated && line.text.starts_with("MIRA (CONT'D)") })
        );
        assert!(l.pages.iter().flat_map(|p| &p.lines).all(|l| l.y <= 708.0));
    }
    #[test]
    fn dual_dialogue_shares_rows() {
        let mut d = Document::default();
        d.paragraphs = vec![
            Paragraph::new(1, Element::Character, "A"),
            Paragraph::new(2, Element::Dialogue, "One."),
            Paragraph::new(3, Element::Character, "B"),
            Paragraph::new(4, Element::Dialogue, "Two."),
        ];
        d.paragraphs[2].dual = true;
        let l = paginate(&d);
        let a = l.pages[0].lines.iter().find(|l| l.text == "One.");
        let z = l.pages[0].lines.iter().find(|l| l.text == "Two.");
        assert_eq!(a.map(|l| l.y), z.map(|l| l.y));
    }

    fn fill_page_rows(count: usize) -> Paragraph {
        Paragraph::new(1, Element::Action, vec!["FILL"; count].join("\n"))
    }

    fn paragraph_page(layout: &Layout, paragraph: Id) -> usize {
        layout
            .pages
            .iter()
            .position(|page| page.lines.iter().any(|line| line.paragraph == paragraph))
            .unwrap()
    }

    #[test]
    fn opening_dialogue_sentence_stays_with_character_cue() {
        let opening = format!(
            "{}.",
            "An opening thought continues across the page".repeat(4)
        );
        let mut d = Document::default();
        d.paragraphs = vec![
            fill_page_rows(50),
            Paragraph::new(2, Element::Character, "MIRA"),
            Paragraph::new(3, Element::Dialogue, opening.clone()),
        ];

        let layout = paginate(&d);
        let cue_page = paragraph_page(&layout, 2);
        let end = opening.chars().count();
        let opening_lines: Vec<_> = layout
            .pages
            .iter()
            .enumerate()
            .flat_map(|(page, p)| {
                p.lines.iter().filter_map(move |line| {
                    (line.paragraph == 3 && line.source_start < end).then_some((
                        page,
                        line.source_start,
                        line.text.as_str(),
                    ))
                })
            })
            .collect();
        assert!(!opening_lines.is_empty());
        assert!(opening_lines.iter().all(|(page, _, _)| *page == cue_page));
        assert!(opening_lines[0].2.starts_with("An opening thought"));
    }

    #[test]
    fn short_speech_moves_as_a_block_when_it_cannot_fit() {
        let mut d = Document::default();
        d.paragraphs = vec![
            fill_page_rows(51),
            Paragraph::new(2, Element::Character, "MIRA"),
            Paragraph::new(3, Element::Dialogue, "First thought."),
            Paragraph::new(4, Element::Dialogue, "Second thought."),
        ];

        let layout = paginate(&d);
        assert_eq!(paragraph_page(&layout, 2), 1);
        assert_eq!(paragraph_page(&layout, 3), 1);
        assert_eq!(paragraph_page(&layout, 4), 1);
        let cue_y = layout.pages[1]
            .lines
            .iter()
            .find(|line| line.paragraph == 2)
            .unwrap()
            .y;
        assert_eq!(cue_y, 72.0);
    }

    #[test]
    fn action_sentence_moves_intact_when_the_page_has_too_little_room() {
        let sentence = format!("{}.", "A continuous action sentence".repeat(5));
        let mut d = Document::default();
        d.paragraphs = vec![
            fill_page_rows(52),
            Paragraph::new(2, Element::Action, sentence),
        ];

        let layout = paginate(&d);
        assert_eq!(paragraph_page(&layout, 2), 1);
        let lines: Vec<_> = layout.pages[1]
            .lines
            .iter()
            .filter(|line| line.paragraph == 2)
            .collect();
        assert!(lines.len() > 1);
        assert!(lines[0].text.starts_with("A continuous action sentence"));
        assert!(lines.last().unwrap().text.ends_with('.'));
    }

    #[test]
    fn a_scene_heading_and_shot_are_kept_with_following_action() {
        for kind in [Element::SceneHeading, Element::Shot] {
            let mut d = Document::default();
            d.paragraphs = vec![
                fill_page_rows(52),
                Paragraph::new(2, kind, "INT. ROOM - DAY"),
                Paragraph::new(3, Element::Action, "A door opens."),
            ];

            let layout = paginate(&d);
            assert_eq!(paragraph_page(&layout, 2), 1);
            assert_eq!(paragraph_page(&layout, 3), 1);
        }
    }

    #[test]
    fn hard_break_and_locked_page_start_at_requested_positions() {
        let mut hard_break = Document::default();
        hard_break.paragraphs = vec![
            Paragraph::new(1, Element::Action, "Before."),
            Paragraph::new(2, Element::PageBreak, ""),
            Paragraph::new(3, Element::Action, "After."),
        ];
        let layout = paginate(&hard_break);
        assert_eq!(paragraph_page(&layout, 3), 1);

        let mut locked = Document::default();
        locked.paragraphs = vec![
            Paragraph::new(1, Element::Action, "Before."),
            Paragraph::new(2, Element::Action, "Locked start."),
        ];
        locked.locked_pages.push(scrupulous_studio_doc::LockedPage {
            paragraph: 2,
            offset: 0,
            label: "7".into(),
            level: 0,
        });
        let layout = paginate(&locked);
        assert_eq!(layout.pages[1].label, "7");
        assert_eq!(paragraph_page(&layout, 2), 1);
    }

    #[test]
    fn sentence_groups_include_closing_quotes_and_final_unpunctuated_text() {
        let rows = vec![("Wait.".into(), 0, 6), ("\" Then leave.".into(), 6, 19)];
        assert_eq!(
            dialogue_sentence_groups("Wait.\" Then leave.", &rows),
            vec![0..1, 1..2]
        );
        assert_eq!(
            dialogue_sentence_groups(
                "One thought without punctuation",
                &[("One thought without punctuation".into(), 0, 31)]
            ),
            vec![0..1]
        );

        let shared_line = vec![
            ("First sentence. A second sentence".into(), 0, 36),
            (" continues here.".into(), 36, 52),
        ];
        assert_eq!(
            dialogue_sentence_groups(
                "First sentence. A second sentence continues here.",
                &shared_line
            ),
            vec![0..2]
        );
    }

    #[test]
    fn sentence_groups_do_not_split_abbreviations_initials_or_decimals() {
        let text =
            "Dr. Lee paid 3.5 dollars. U.S. agents arrived. A. Smith agreed. Then they left.";
        let first_end = "Dr. Lee paid 3.5 dollars.".chars().count();
        let second_end = "Dr. Lee paid 3.5 dollars. U.S. agents arrived."
            .chars()
            .count();
        let third_end = "Dr. Lee paid 3.5 dollars. U.S. agents arrived. A. Smith agreed."
            .chars()
            .count();
        let rows = vec![
            ("Dr. Lee paid 3.5 dollars.".into(), 0, first_end),
            (" U.S. agents arrived.".into(), first_end, second_end),
            (" A. Smith agreed.".into(), second_end, third_end),
            (" Then they left.".into(), third_end, text.chars().count()),
        ];
        assert_eq!(
            dialogue_sentence_groups(text, &rows),
            vec![0..1, 1..2, 2..3, 3..4]
        );
    }

    #[test]
    fn a_shared_line_is_reflowed_only_when_the_following_sentence_wont_fit() {
        let doc = Document::default();
        let paragraph = Paragraph::new(
            7,
            Element::Dialogue,
            "First. This sentence needs more than one display row to finish.",
        );
        let prepared = PaginationCache::default().prepare(&doc, &paragraph, 15, 15);
        let rows = prepared.rows.clone();
        let cuts = sentence_cut_positions(&paragraph.text);
        let cut = cuts[0];
        assert!(rows[0].1 < cut && cut < rows[0].2);
        assert!(should_reflow_at_sentence(
            &doc, &paragraph, &rows[0].0, rows[0].1, cut, &prepared, 15, 54, 2, true,
        ));
        assert!(!should_reflow_at_sentence(
            &doc, &paragraph, &rows[0].0, rows[0].1, cut, &prepared, 15, 54, 54, true,
        ));
        let mut reflowed = rows;
        assert!(split_rows_at_sentence_boundary(
            &doc,
            &paragraph,
            &mut reflowed,
            0,
            cut,
            15,
        ));
        assert_eq!(reflowed[0].0, "First.");
        assert!(reflowed[1].0.starts_with("This"));
    }

    #[test]
    fn action_reflows_a_shared_sentence_boundary_at_the_page_edge() {
        let mut doc = Document::default();
        let mut narrow_action = doc
            .element_definitions
            .iter()
            .find(|definition| definition.name == "Action")
            .unwrap()
            .clone();
        narrow_action.name = "Narrow Action".into();
        narrow_action.right = 3.0;
        doc.element_definitions.push(narrow_action);
        let mut action = Paragraph::new(
            2,
            Element::General,
            "First. This sentence needs more than one display row to finish.",
        );
        action.definition = Some("Narrow Action".into());
        doc.paragraphs = vec![fill_page_rows(51), action];
        let layout = paginate(&doc);
        let last_action = layout.pages[0]
            .lines
            .iter()
            .rev()
            .find(|line| line.paragraph == 2)
            .unwrap();
        assert_eq!(last_action.text, "First.");
        let next_action = layout.pages[1]
            .lines
            .iter()
            .find(|line| line.paragraph == 2)
            .unwrap();
        assert!(next_action.text.starts_with("This"));
    }

    #[test]
    fn character_cue_never_lands_at_the_bottom_without_its_first_sentence() {
        let mut d = Document::default();
        d.paragraphs = vec![
            fill_page_rows(52),
            Paragraph::new(2, Element::Character, "MIRA"),
            Paragraph::new(3, Element::Dialogue, "Her first complete sentence."),
        ];

        let layout = paginate(&d);
        let cue_page = paragraph_page(&layout, 2);
        assert_eq!(paragraph_page(&layout, 3), cue_page);
        assert!(layout.pages[0].lines.iter().all(|line| line.paragraph != 2));
    }

    #[test]
    fn multi_page_speech_breaks_between_sentences_and_marks_both_pages() {
        let dialogue = vec!["A complete sentence ends here."; 100].join("\n");
        let mut d = Document::default();
        d.more_continues.dialogue_continued_text = "(CONT’D)".into();
        d.more_continues.automatic_character_continued = false;
        d.paragraphs = vec![
            Paragraph::new(1, Element::Character, "MIRA"),
            Paragraph::new(2, Element::Dialogue, dialogue),
        ];

        let layout = paginate(&d);
        assert!(layout.pages.len() > 1);
        let first_page = &layout.pages[0];
        let last_speech_line = first_page
            .lines
            .iter()
            .rev()
            .find(|line| line.paragraph == 2 && !line.generated)
            .unwrap();
        assert!(last_speech_line.text.ends_with('.'));
        assert!(
            first_page
                .lines
                .iter()
                .any(|line| line.generated && line.text == "(MORE)")
        );
        assert!(
            layout.pages[1]
                .lines
                .iter()
                .any(|line| { line.generated && line.text == "MIRA (CONT’D)" })
        );
        assert!(
            layout.pages[1]
                .lines
                .iter()
                .all(|line| { !line.generated || line.text != "(CONT’D)" })
        );
        for page in layout.pages.iter().take(layout.pages.len() - 1) {
            let final_dialogue_line = page
                .lines
                .iter()
                .rev()
                .find(|line| line.paragraph == 2 && !line.generated)
                .unwrap();
            assert!(
                final_dialogue_line.text.ends_with('.'),
                "page {} ended in the middle of a dialogue sentence: {:?}",
                page.number,
                final_dialogue_line.text
            );
            assert!(
                page.lines
                    .iter()
                    .any(|line| line.generated && line.text == "(MORE)")
            );
        }
    }

    #[test]
    fn dialogue_reflows_a_shared_sentence_boundary_at_the_page_edge() {
        let dialogue = "Mira sees the light. Then she turns away. ".repeat(250);
        let mut d = Document::default();
        d.paragraphs = vec![
            fill_page_rows(48),
            Paragraph::new(2, Element::Character, "MIRA"),
            Paragraph::new(3, Element::Dialogue, dialogue.clone()),
        ];

        let layout = paginate(&d);
        assert!(layout.pages.len() > 1);
        let dialogue_characters: Vec<_> = dialogue.chars().collect();
        let reflowed_transition = layout.pages.windows(2).find_map(|pages| {
            let previous = pages[0]
                .lines
                .iter()
                .rev()
                .find(|line| line.paragraph == 3 && !line.generated)?;
            let next = pages[1]
                .lines
                .iter()
                .find(|line| line.paragraph == 3 && !line.generated)?;
            let gap_is_whitespace = next.source_start > previous.source_end
                && dialogue_characters[previous.source_end..next.source_start]
                    .iter()
                    .all(|c| c.is_whitespace());
            (previous.text.ends_with('.') && gap_is_whitespace).then_some((previous, next))
        });
        assert!(
            reflowed_transition.is_some(),
            "no page break landed on a sentence boundary"
        );
        assert!(layout.pages.iter().any(|page| {
            page.lines
                .iter()
                .any(|line| line.paragraph == 3 && line.generated && line.text == "(MORE)")
        }));
        assert_eq!(paragraph_page(&layout, 2), paragraph_page(&layout, 3));
    }

    #[test]
    fn repeated_character_gets_continued_after_action_interrupts_speech() {
        let mut d = Document::default();
        d.more_continues.dialogue_continued_text = "(CONT’D)".into();
        d.paragraphs = vec![
            Paragraph::new(1, Element::Character, "MIRA"),
            Paragraph::new(2, Element::Dialogue, "First thought."),
            Paragraph::new(3, Element::Action, "She looks away."),
            Paragraph::new(4, Element::Character, "MIRA"),
            Paragraph::new(5, Element::Dialogue, "Another thought."),
        ];

        let layout = paginate(&d);
        let character_line = layout
            .pages
            .iter()
            .flat_map(|page| &page.lines)
            .find(|line| line.paragraph == 4 && line.text == "MIRA")
            .unwrap();
        let contd_line = layout
            .pages
            .iter()
            .flat_map(|page| &page.lines)
            .find(|line| line.paragraph == 4 && line.generated && line.text == "(CONT’D)")
            .unwrap();
        assert_eq!(contd_line.y, character_line.y - 3.0);
        let expected_x = character_line.x + ("MIRA".len() + 1) as f32 * SCREENPLAY_CHAR_WIDTH;
        assert!(
            (contd_line.x - expected_x).abs() < 0.01,
            "expected one space before (CONT'D): got x={}, expected x={}",
            contd_line.x,
            expected_x
        );
    }

    #[test]
    fn alternating_speakers_do_not_get_continued_and_new_scene_resets_speaker() {
        let mut d = Document::default();
        d.paragraphs = vec![
            Paragraph::new(1, Element::SceneHeading, "INT. ROOM - DAY"),
            Paragraph::new(2, Element::Character, "MIRA (V.O.)"),
            Paragraph::new(3, Element::Dialogue, "I saw it."),
            Paragraph::new(4, Element::Character, "JON"),
            Paragraph::new(5, Element::Dialogue, "Saw what?"),
            Paragraph::new(6, Element::Character, "MIRA"),
            Paragraph::new(7, Element::Dialogue, "The light."),
            Paragraph::new(8, Element::Action, "She steps closer."),
            Paragraph::new(9, Element::Character, "MIRA"),
            Paragraph::new(10, Element::Dialogue, "It was blinding."),
            Paragraph::new(11, Element::SceneHeading, "EXT. STREET - NIGHT"),
            Paragraph::new(12, Element::Character, "MIRA"),
            Paragraph::new(13, Element::Dialogue, "It's gone."),
        ];

        let layout = paginate(&d);
        let lines: Vec<_> = layout.pages.iter().flat_map(|page| &page.lines).collect();
        // Paragraph 6 is MIRA after JON spoke -> should NOT have (CONT'D)
        assert!(
            !lines
                .iter()
                .any(|line| line.paragraph == 6 && line.generated && line.text == "(CONT'D)")
        );
        // Paragraph 9 is MIRA speaking again after Action with no other speaker -> SHOULD have (CONT'D)
        assert!(
            lines
                .iter()
                .any(|line| line.paragraph == 9 && line.generated && line.text == "(CONT'D)")
        );
        // Paragraph 12 is MIRA in a new scene -> should NOT have (CONT'D)
        assert!(
            !lines
                .iter()
                .any(|line| line.paragraph == 12 && line.generated && line.text == "(CONT'D)")
        );
    }

    #[test]
    fn automatic_character_continued_respects_document_setting() {
        let mut d = Document::default();
        d.more_continues.automatic_character_continued = false;
        d.paragraphs = vec![
            Paragraph::new(1, Element::Character, "MIRA"),
            Paragraph::new(2, Element::Dialogue, "First thought."),
            Paragraph::new(3, Element::Action, "She looks away."),
            Paragraph::new(4, Element::Character, "MIRA"),
            Paragraph::new(5, Element::Dialogue, "Another thought."),
        ];

        let layout = paginate(&d);
        assert!(
            !layout
                .pages
                .iter()
                .flat_map(|page| &page.lines)
                .any(|line| { line.paragraph == 4 && line.generated && line.text == "(CONT'D)" })
        );
    }

    #[test]
    fn custom_elements_paginated_as_dialogue_keep_speaker_and_mark_breaks() {
        let mut d = Document::default();
        let mut lyrics = d
            .element_definitions
            .iter()
            .find(|definition| definition.name == "Dialogue")
            .unwrap()
            .clone();
        lyrics.name = "Sung Dialogue".into();
        lyrics.paginate_as = Element::Dialogue;
        d.element_definitions.push(lyrics);
        let mut lyric_paragraph = Paragraph::new(2, Element::Lyrics, "A sung line. ".repeat(250));
        lyric_paragraph.definition = Some("Sung Dialogue".into());
        d.paragraphs = vec![
            Paragraph::new(1, Element::Character, "MIRA"),
            lyric_paragraph,
        ];

        let layout = paginate(&d);
        assert!(layout.pages.len() > 1);
        assert!(
            layout
                .pages
                .iter()
                .flat_map(|page| &page.lines)
                .any(|line| { line.paragraph == 2 && line.generated && line.text == "(MORE)" })
        );
        assert!(
            layout
                .pages
                .iter()
                .flat_map(|page| &page.lines)
                .any(|line| {
                    line.paragraph == 1 && line.generated && line.text == "MIRA (CONT'D)"
                })
        );
    }

    #[test]
    fn custom_start_new_page_behavior_is_applied() {
        let mut d = Document::default();
        let mut act = d
            .element_definitions
            .iter()
            .find(|definition| definition.name == "Action")
            .unwrap()
            .clone();
        act.name = "Act Title".into();
        act.start_new_page = true;
        d.element_definitions.push(act);
        let mut title = Paragraph::new(2, Element::General, "ACT TWO");
        title.definition = Some("Act Title".into());
        d.paragraphs = vec![Paragraph::new(1, Element::Action, "Before."), title];

        let layout = paginate(&d);
        assert_eq!(paragraph_page(&layout, 2), 1);
    }

    #[test]
    fn multi_cam_sitcom_renders_uppercase_action_and_double_spaced_speech() {
        let mut document = Document::new_multi_cam_sitcom();
        let mut act = Paragraph::new(1, Element::General, "ACT ONE");
        act.definition = Some("New Act".into());
        let mut next_act = Paragraph::new(6, Element::General, "ACT TWO");
        next_act.definition = Some("New Act".into());
        document.paragraphs = vec![
            act,
            Paragraph::new(2, Element::SceneHeading, "INT. KITCHEN - DAY"),
            Paragraph::new(3, Element::Action, "The guest opens the door."),
            Paragraph::new(4, Element::Character, "HOST"),
            Paragraph::new(
                5,
                Element::Dialogue,
                "The kitchen is through here. We have everything you need. Please make yourself at home.",
            ),
            next_act,
        ];
        document.next_id = 7;
        document.validate().unwrap();
        let layout = paginate(&document);
        let lines = layout
            .pages
            .iter()
            .flat_map(|page| &page.lines)
            .collect::<Vec<_>>();
        let action = lines.iter().find(|line| line.paragraph == 3).unwrap();
        assert_eq!(action.text, "THE GUEST OPENS THE DOOR.");
        assert_eq!(action.x, 90.0);
        assert_eq!(action.line_height, 12.0);
        let heading = lines.iter().find(|line| line.paragraph == 2).unwrap();
        assert!(heading.style.underline && !heading.style.bold);
        let cue = lines.iter().find(|line| line.paragraph == 4).unwrap();
        assert_eq!(cue.x, 234.0);
        let speech = lines
            .iter()
            .filter(|line| line.paragraph == 5)
            .collect::<Vec<_>>();
        assert!(speech.len() >= 2);
        assert!(
            speech
                .iter()
                .all(|line| line.x == 144.0 && line.line_height == 24.0)
        );
        assert_eq!(speech[1].y - speech[0].y, 24.0);
        assert_eq!(paragraph_page(&layout, 6), paragraph_page(&layout, 1) + 1);
    }

    #[test]
    fn scene_heading_never_lands_at_bottom_without_action() {
        // Page capacity is 54 lines.
        // fill_page_rows(51) leaves 3 lines available on page 0.
        // INT. OFFICE - DAY has space_before = 2 (24pt) if b.y > 72.0, or 12pt for Action.
        // When space is tight, Scene Heading + Action must move to page 1 together.
        for fill_count in [51, 52] {
            let mut d = Document::default();
            d.paragraphs = vec![
                fill_page_rows(fill_count),
                Paragraph::new(2, Element::SceneHeading, "INT. OFFICE - DAY"),
                Paragraph::new(3, Element::Action, "Alice enters the room."),
            ];

            let layout = paginate(&d);
            let heading_page = paragraph_page(&layout, 2);
            let action_page = paragraph_page(&layout, 3);
            assert_eq!(
                heading_page, action_page,
                "Scene Heading (page {heading_page}) and Action (page {action_page}) must be on same page"
            );
            assert_eq!(
                heading_page, 1,
                "Scene Heading must move to page 1 rather than appearing alone at bottom of page 0"
            );
            assert!(
                layout.pages[0].lines.iter().all(|l| l.paragraph != 2),
                "Page 0 must not contain the Scene Heading without Action"
            );
        }
    }

    #[test]
    fn character_heading_never_lands_at_bottom_without_dialogue() {
        // Page capacity is 54 lines.
        // With 52 rows filled, remaining space is 2 lines.
        // Character needs space_before (1 line) + Character name (1 line) = 2 lines.
        // If Dialogue cannot fit on page 0, Character must NOT stay alone on page 0.
        let mut d = Document::default();
        d.paragraphs = vec![
            fill_page_rows(52),
            Paragraph::new(2, Element::Character, "BOB"),
            Paragraph::new(3, Element::Dialogue, "I cannot believe you did that."),
        ];

        let layout = paginate(&d);
        let cue_page = paragraph_page(&layout, 2);
        let dialogue_page = paragraph_page(&layout, 3);
        assert_eq!(
            cue_page, dialogue_page,
            "Character cue and Dialogue must be on the same page"
        );
        assert_eq!(
            cue_page, 1,
            "Character cue must move to page 1 instead of landing alone at bottom of page 0"
        );

        // Also test Character + Parenthetical + Dialogue
        let mut d2 = Document::default();
        d2.paragraphs = vec![
            fill_page_rows(51),
            Paragraph::new(2, Element::Character, "BOB"),
            Paragraph::new(3, Element::Parenthetical, "(whispering)"),
            Paragraph::new(4, Element::Dialogue, "Keep quiet."),
        ];

        let layout2 = paginate(&d2);
        let cue_page2 = paragraph_page(&layout2, 2);
        let paren_page2 = paragraph_page(&layout2, 3);
        let dialogue_page2 = paragraph_page(&layout2, 4);
        assert_eq!(cue_page2, 1);
        assert_eq!(paren_page2, 1);
        assert_eq!(dialogue_page2, 1);
    }

    #[test]
    fn screenplay_dialogue_only_overhangs_the_column_for_a_hyphen() {
        let mut doc = Document::default();
        doc.paragraphs = vec![
            Paragraph::new(1, Element::Character, "MIRA"),
            Paragraph::new(2, Element::Dialogue, format!("{}-", "a".repeat(35))),
            Paragraph::new(3, Element::Dialogue, format!("{}b", "a".repeat(35))),
        ];
        let layout = paginate(&doc);
        let lines = &layout.pages[0].lines;
        assert_eq!(lines.iter().filter(|line| line.paragraph == 2).count(), 1);
        assert_eq!(lines.iter().filter(|line| line.paragraph == 3).count(), 2);
    }
}
