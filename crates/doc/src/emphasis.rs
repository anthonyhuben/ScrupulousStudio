//! Screenplay emphasis syntax shared by the text editor, pagination, and interchange.
use crate::{Document, Paragraph, TextStyle, TextStyleRange};
use std::ops::Range;

#[derive(Clone, Debug)]
pub struct Pair {
    pub open: Range<usize>,
    pub close: Range<usize>,
}

impl Pair {
    /// The editor's format control uses the same underline action for both spellings.
    pub fn marker<'a>(&self, text: &'a str) -> &'a str {
        match &text[self.open.clone()] {
            "__" => "_",
            marker => marker,
        }
    }
}

fn before_or_after_boundary(text: &str, at: usize) -> bool {
    let previous = text[..at].chars().next_back();
    let next = text[at + 1..].chars().next();
    previous != Some('+')
        && next != Some('+')
        && !(previous.is_some_and(char::is_alphanumeric) && next.is_some_and(char::is_alphanumeric))
}

pub fn pairs(text: &str) -> Vec<Pair> {
    if !text.contains(['*', '_', '~', '+']) && !text.contains("%%") {
        return Vec::new();
    }
    let mut pairs = Vec::new();
    let mut pending: [Option<(usize, usize)>; 6] = [None; 6];
    let mut destinations = if text.contains("](") {
        crate::markup::links(text)
    } else {
        Vec::new()
    }
    .into_iter()
    .map(|link| link.destination)
    .peekable();
    let mut i = 0;
    while i < text.len() {
        if destinations
            .peek()
            .is_some_and(|destination| i >= destination.start)
            && let Some(destination) = destinations.next()
        {
            i = i.max(destination.end + 1);
            continue;
        }
        let rest = &text[i..];
        let c = rest.chars().next().unwrap_or_default();
        if c == '\n' || c == '\r' {
            pending.fill(None);
        } else if c == '\\' {
            i += 1;
            i += text[i..].chars().next().map_or(0, char::len_utf8);
            continue;
        } else if rest.starts_with("%%") {
            let end = i + 2;
            let before = text[..i].chars().next_back();
            let after = text[end..].chars().next();
            if before.is_some_and(|character| !character.is_whitespace())
                && let Some((open, 2)) = pending[5]
            {
                pairs.push(Pair {
                    open: open..open + 2,
                    close: i..end,
                });
                pending[5] = None;
            } else if after.is_some_and(|character| !character.is_whitespace()) {
                pending[5] = Some((i, 2));
            }
            i = end;
            continue;
        } else if c == '*'
            || c == '_'
            || rest.starts_with("~~")
            || c == '+' && before_or_after_boundary(text, i)
        {
            let len = if c == '*' {
                rest.bytes().take_while(|c| *c == b'*').count()
            } else if c == '+' || c == '_' && !rest.starts_with("__") {
                1
            } else {
                2
            };
            let end = i + len;
            let before = text[..i].chars().next_back();
            let after = text[end..].chars().next();
            // Underscores embedded in identifiers are literal punctuation.
            if c == '_'
                && len == 1
                && before.is_some_and(char::is_alphanumeric)
                && after.is_some_and(char::is_alphanumeric)
            {
                i = end;
                continue;
            }
            let mut remaining = len;
            let mut at = i;
            if before.is_some_and(|c| !c.is_whitespace()) {
                loop {
                    let kinds: &[usize] = match c {
                        '*' => &[0, 1],
                        '_' => &[2],
                        '+' => &[4],
                        _ => &[3],
                    };
                    let next = kinds
                        .iter()
                        .filter_map(|kind| {
                            pending[*kind]
                                .filter(|&(open, size)| {
                                    size <= remaining
                                        && open + size < i
                                        && (c != '_' || size == len)
                                })
                                .map(|(open, size)| (*kind, open, size))
                        })
                        .max_by_key(|(_, open, _)| *open);
                    let Some((kind, open, size)) = next else {
                        break;
                    };
                    pairs.push(Pair {
                        open: open..open + size,
                        close: at..at + size,
                    });
                    pending[kind] = None;
                    at += size;
                    remaining -= size;
                }
            }
            if after.is_some_and(|c| !c.is_whitespace()) && remaining <= 3 {
                while remaining > 0 {
                    let (kind, size) = match c {
                        '*' if remaining >= 2 => (0, 2),
                        '*' => (1, 1),
                        '_' => (2, len),
                        '+' => (4, 1),
                        _ => (3, 2),
                    };
                    if remaining < size {
                        break;
                    }
                    pending[kind] = Some((at, size));
                    at += size;
                    remaining -= size;
                }
            }
            i = end;
            continue;
        }
        i += c.len_utf8();
    }
    pairs
}

/// Remove matched inline styles, preserving unpaired markers and escapes' contents.
pub fn plain_text(text: &str) -> String {
    let mut markers: Vec<_> = pairs(text)
        .into_iter()
        .flat_map(|pair| [pair.open, pair.close])
        .collect();
    markers.sort_by_key(|range| range.start);
    let mut out = String::new();
    let mut chars = text.char_indices().peekable();
    let mut marker = markers.iter().peekable();
    while let Some((i, c)) = chars.next() {
        while marker.peek().is_some_and(|range| range.end <= i) {
            marker.next();
        }
        if marker.peek().is_some_and(|range| range.contains(&i)) {
            continue;
        }
        if c == '\\'
            && chars
                .peek()
                .is_some_and(|(_, c)| matches!(c, '*' | '_' | '~' | '+' | '|' | '\\'))
        {
            if let Some((_, escaped)) = chars.next() {
                out.push(escaped);
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Quickly identifies text that could contain a delimiter or escaped punctuation.
pub fn may_contain(text: &str) -> bool {
    text.contains(['*', '_', '~', '+', '\\'])
        || text.contains("%%")
        || text.contains("](")
        || text.contains(" :: ")
}

/// Byte offsets of escape characters that belong to printable punctuation.
pub fn escapes(text: &str) -> Vec<usize> {
    let mut chars = text.char_indices().peekable();
    let mut escapes = Vec::new();
    while let Some((byte, character)) = chars.next() {
        if character == '\\'
            && chars
                .peek()
                .is_some_and(|(_, c)| matches!(c, '*' | '_' | '~' | '+' | '|' | '\\'))
        {
            escapes.push(byte);
            chars.next();
        }
    }
    escapes
}

const MARKERS: [&str; 5] = ["_", "**", "*", "~~", "+"];

fn flags(style: TextStyle) -> [bool; 5] {
    [
        style.underline,
        style.bold,
        style.italic,
        style.strikethrough,
        style.highlight,
    ]
}

fn set(style: &mut TextStyle, marker: usize) -> &mut bool {
    match marker {
        0 => &mut style.underline,
        1 => &mut style.bold,
        2 => &mut style.italic,
        3 => &mut style.strikethrough,
        _ => &mut style.highlight,
    }
}

#[derive(Clone, Copy)]
pub struct StyledChar {
    pub character: char,
    /// Unicode scalar offset in the editable text, including delimiters.
    pub source: usize,
    pub style: TextStyle,
}

pub fn styled_chars(text: &str) -> Vec<StyledChar> {
    styled_chars_with(text, |_| true)
}

pub fn styled_chars_with(text: &str, enabled: impl Fn(&str) -> bool) -> Vec<StyledChar> {
    let mut delimiters = Vec::new();
    for pair in pairs(text) {
        if !enabled(pair.marker(text)) {
            continue;
        }
        let marker = if pair.marker(text) == "%%" {
            Some(5)
        } else {
            MARKERS
                .iter()
                .position(|marker| *marker == pair.marker(text))
        };
        if let Some(marker) = marker {
            delimiters.push((pair.open, marker, true));
            delimiters.push((pair.close, marker, false));
        }
    }
    delimiters.sort_unstable_by_key(|(range, _, _)| range.start);
    let mut delimiters = delimiters.into_iter().peekable();
    let mut characters = Vec::new();
    let mut chars = text.char_indices().enumerate().peekable();
    let mut style = TextStyle::default();
    while let Some((mut source, (index, mut character))) = chars.next() {
        if delimiters
            .peek()
            .is_some_and(|(range, _, _)| range.start == index)
            && let Some((range, marker, open)) = delimiters.next()
        {
            if marker < MARKERS.len() {
                *set(&mut style, marker) = open;
            }
            while chars.peek().is_some_and(|(_, (byte, _))| *byte < range.end) {
                chars.next();
            }
            continue;
        }
        if character == '\\'
            && chars
                .peek()
                .is_some_and(|(_, (_, c))| matches!(c, '*' | '_' | '~' | '+' | '|' | '\\'))
            && let Some((escaped_source, (_, escaped))) = chars.next()
        {
            character = escaped;
            source = escaped_source;
        }
        characters.push(StyledChar {
            character,
            source,
            style,
        });
    }
    characters
}

pub fn display_chars(text: &str, preferences: crate::markup::MarkupPreferences) -> Vec<StyledChar> {
    let mut chars = styled_chars_with(text, |marker| preferences.allows_marker(marker));
    let links = if preferences.links && text.contains("](") {
        crate::markup::links(text)
    } else {
        Vec::new()
    };
    let term = preferences
        .term_lists
        .then(|| crate::markup::term_separator(text))
        .flatten();
    if !links.is_empty() || term.is_some() {
        let byte_offsets = text
            .char_indices()
            .map(|(byte, _)| byte)
            .collect::<Vec<_>>();
        let mut links = links.iter().peekable();
        chars.retain_mut(|item| {
            let byte = byte_offsets[item.source];
            if let Some(term) = &term {
                if term.contains(&byte) {
                    return false;
                }
                item.style.bold |= byte < term.start.saturating_sub(1);
            }
            while links.peek().is_some_and(|link| link.destination.end < byte) {
                links.next();
            }
            links.peek().is_none_or(|link| {
                if link.label.contains(&byte) {
                    item.style.underline = true;
                    true
                } else {
                    byte + 1 < link.label.start
                }
            })
        });
    }
    chars
}

pub fn combine(base: TextStyle, emphasis: TextStyle) -> TextStyle {
    TextStyle {
        bold: base.bold || emphasis.bold,
        italic: base.italic || emphasis.italic,
        underline: base.underline || emphasis.underline,
        strikethrough: base.strikethrough || emphasis.strikethrough,
        highlight: base.highlight || emphasis.highlight,
    }
}

pub fn styled_runs(text: &str, base: TextStyle) -> Vec<(String, TextStyle)> {
    let mut runs: Vec<(String, TextStyle)> = Vec::new();
    for character in styled_chars(text) {
        let style = combine(base, character.style);
        if let Some((text, _)) = runs.last_mut().filter(|(_, previous)| *previous == style) {
            text.push(character.character);
        } else {
            runs.push((character.character.to_string(), style));
        }
    }
    runs
}

/// Serializes editable emphasis and absolute formatting ranges into screenplay markup.
pub fn paragraph_markup(paragraph: &Paragraph, base: TextStyle) -> String {
    let mut characters = styled_chars(&paragraph.text);
    for item in &mut characters {
        let style = TextStyleRange::at(&paragraph.style_ranges, item.source).unwrap_or(base);
        item.style = combine(style, item.style);
    }
    // Keep the parentheses outside the emphasis delimiters so Fountain readers
    // recognize the line as a parenthetical.
    if paragraph.kind == crate::Element::Parenthetical {
        if let Some(item) = characters.first_mut().filter(|item| item.character == '(') {
            item.style = TextStyle::default();
        }
        if let Some(item) = characters.last_mut().filter(|item| item.character == ')') {
            item.style = TextStyle::default();
        }
    }
    encode(characters).0
}

/// Converts literal PDF text and absolute formatting to the editor's own markup.
pub fn mark_paragraph(paragraph: &mut Paragraph) {
    mark_imported_paragraph(paragraph, Some(paragraph.style), true, false);
}

/// Converts recovered text emphasis to editable markers. FDX text is literal, even
/// where its punctuation looks like a pair of editor delimiters.
pub fn mark_imported_document(document: &mut Document) {
    let fdx = document.fdx_source.is_some();
    if document
        .fdx_source
        .as_ref()
        .is_some_and(|source| source.editable_emphasis)
    {
        return;
    }
    let locks = lock_indices(document);
    for index in 0..document.paragraphs.len() {
        let paragraph = &document.paragraphs[index];
        let inherited = document.paragraph_style(paragraph);
        let structural_bold = paragraph.kind == crate::Element::SceneHeading;
        let inferred = TextStyle {
            bold: structural_bold,
            ..TextStyle::default()
        };
        let base = if !paragraph.style_ranges.is_empty()
            || paragraph.style_override && paragraph.style != TextStyle::default()
            || fdx && inherited != inferred && inherited != TextStyle::default()
        {
            Some(inherited)
        } else if !fdx && paragraph.style != inferred && paragraph.style != TextStyle::default() {
            // Some importers set the recovered flags on the paragraph without the override bit.
            Some(combine(inherited, paragraph.style))
        } else {
            None
        };
        let paragraph = &mut document.paragraphs[index];
        if let Some(offsets) = mark_imported_paragraph(paragraph, base, fdx, fdx) {
            let end = paragraph.text.chars().count();
            let offset = |source| imported_offset(&offsets, source, end);
            remap_document_anchors(document, &locks, index, offset);
        }
    }
    if let Some(source) = &mut document.fdx_source {
        source.editable_emphasis = true;
    }
}

fn mark_imported_paragraph(
    paragraph: &mut Paragraph,
    base: Option<TextStyle>,
    literal: bool,
    preserve_whitespace_styles: bool,
) -> Option<Vec<Range<usize>>> {
    let has_styles = base.is_some_and(|style| style != TextStyle::default())
        || !paragraph.style_ranges.is_empty();
    let has_delimiters = may_contain(&paragraph.text);
    if !has_styles
        && !(literal
            && has_delimiters
            && (!pairs(&paragraph.text).is_empty() || !escapes(&paragraph.text).is_empty()))
    {
        return None;
    }
    let existing = (!literal && has_delimiters).then(|| styled_chars(&paragraph.text));
    let text_len = paragraph.text.chars().count();
    let has_markup = existing
        .as_ref()
        .is_some_and(|chars| chars.len() != text_len);
    let chars = if has_markup {
        existing.unwrap_or_default()
    } else {
        paragraph
            .text
            .chars()
            .enumerate()
            .map(|(source, character)| StyledChar {
                character,
                source,
                style: TextStyle::default(),
            })
            .collect()
    };
    let characters = chars
        .into_iter()
        .map(|mut item| {
            if let Some(base) = base {
                let style =
                    TextStyleRange::at(&paragraph.style_ranges, item.source).unwrap_or(base);
                item.style = combine(style, item.style);
            }
            item
        })
        .collect::<Vec<_>>();
    let (mut marked, mut ranges) = encode(characters.clone());
    let parsed = styled_chars(&marked);
    let encoded = marked.len() <= 512 * 1024
        && parsed.len() == characters.len()
        && parsed.iter().zip(&characters).all(|(actual, expected)| {
            actual.character == expected.character
                && (actual.character.is_whitespace() || actual.style == expected.style)
        });
    if !encoded {
        if !literal || !has_delimiters {
            return None;
        }
        // Literal delimiter characters still need to survive a native FDX save.
        (marked, ranges) = encode(
            characters
                .iter()
                .map(|item| StyledChar {
                    style: TextStyle::default(),
                    ..*item
                })
                .collect(),
        );
    }
    if marked == paragraph.text || marked.len() > 512 * 1024 {
        return None;
    }
    let mut offsets = Vec::with_capacity(text_len);
    for (item, range) in characters.iter().zip(&ranges) {
        offsets.resize(item.source + 1, range.clone());
    }
    if base.is_some() && encoded {
        paragraph.style = TextStyle::default();
        paragraph.style_ranges.clear();
        paragraph.style_override = true;
        if preserve_whitespace_styles {
            for ((item, parsed), range) in characters.iter().zip(parsed).zip(&ranges) {
                if item.style != parsed.style {
                    TextStyleRange::push(
                        &mut paragraph.style_ranges,
                        range.start,
                        range.end,
                        item.style,
                    );
                }
            }
        }
    } else if base.is_some() {
        for range in &mut paragraph.style_ranges {
            range.start = ranges[range.start].start;
            range.end = ranges[range.end - 1].end;
        }
    }
    let end = marked.chars().count();
    remap_paragraph_anchors(paragraph, |source| imported_offset(&offsets, source, end));
    paragraph.text = marked;
    Some(offsets)
}

fn imported_offset(offsets: &[Range<usize>], source: usize, end: usize) -> usize {
    if source == 0 {
        0
    } else {
        offsets.get(source).map_or(end, |range| range.start)
    }
}

/// Encodes styled characters and returns the source range of each visible glyph.
fn encode(mut characters: Vec<StyledChar>) -> (String, Vec<Range<usize>>) {
    // Delimiters bind to text. A space may carry a style only when the style
    // continues on both sides, and each newline closes the active markers.
    let mut i = 0;
    while i < characters.len() {
        if !characters[i].character.is_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        while i < characters.len() && characters[i].character.is_whitespace() {
            i += 1;
        }
        let available = characters[start..i]
            .iter()
            .map(|item| {
                if matches!(item.character, '\n' | '\r') {
                    TextStyle::default()
                } else {
                    item.style
                }
            })
            .reduce(TextStyle::intersection)
            .unwrap_or_default();
        let style = start.checked_sub(1).zip(characters.get(i)).map_or(
            TextStyle::default(),
            |(left, right)| {
                let mut style = TextStyle::default();
                let left = flags(characters[left].style);
                let right = flags(right.style);
                let available = flags(available);
                for index in 0..MARKERS.len() {
                    if left[index] != right[index] || left[index] && !available[index] {
                        break;
                    }
                    *set(&mut style, index) = left[index];
                }
                style
            },
        );
        for character in &mut characters[start..i] {
            character.style = style;
        }
    }
    let mut text = String::new();
    let mut offsets = Vec::with_capacity(characters.len());
    let mut count = 0;
    let mut open: Vec<usize> = Vec::with_capacity(MARKERS.len());
    let mut next: Vec<usize> = Vec::with_capacity(MARKERS.len());
    let mut underline_marker = "_";
    let in_word = |offset: usize| {
        offset > 0
            && offset < characters.len()
            && characters[offset - 1].character.is_alphanumeric()
            && characters[offset].character.is_alphanumeric()
    };
    for (index, item) in characters.iter().enumerate() {
        next.clear();
        next.extend(
            flags(item.style)
                .iter()
                .enumerate()
                .filter_map(|(index, &enabled)| enabled.then_some(index)),
        );
        let common = open.iter().zip(&next).take_while(|(a, b)| a == b).count();
        for &marker in open[common..].iter().rev() {
            let delimiter = if marker == 0 {
                underline_marker
            } else {
                MARKERS[marker]
            };
            text.push_str(delimiter);
            count += delimiter.len();
        }
        for &marker in &next[common..] {
            let delimiter = if marker == 0 {
                let end = index
                    + characters[index..]
                        .iter()
                        .take_while(|item| item.style.underline)
                        .count();
                // Double underscores disambiguate underlined fragments inside words.
                underline_marker = if in_word(index) || in_word(end) {
                    "__"
                } else {
                    "_"
                };
                underline_marker
            } else {
                MARKERS[marker]
            };
            text.push_str(delimiter);
            count += delimiter.len();
        }
        std::mem::swap(&mut open, &mut next);
        let start = count;
        if matches!(item.character, '*' | '_' | '~' | '+' | '|' | '\\') {
            text.push('\\');
            count += 1;
        }
        text.push(item.character);
        count += 1;
        offsets.push(start..count);
    }
    for marker in open.into_iter().rev() {
        text.push_str(if marker == 0 {
            underline_marker
        } else {
            MARKERS[marker]
        });
    }
    (text, offsets)
}

pub fn selection_has_style(text: &str, start: usize, end: usize, marker: &str) -> bool {
    let Some(marker) = MARKERS.iter().position(|item| *item == marker) else {
        return false;
    };
    selection_style(text, start..end, TextStyle::default(), &[], true)
        .is_some_and(|style| flags(style)[marker])
}

/// Finds the styles shared by the printable, non-whitespace characters in a selection.
pub fn selection_style(
    text: &str,
    selection: Range<usize>,
    base: TextStyle,
    ranges: &[TextStyleRange],
    inline_markup: bool,
) -> Option<TextStyle> {
    if inline_markup {
        return styled_chars(text)
            .into_iter()
            .filter(|item| selection.contains(&item.source) && !item.character.is_whitespace())
            .map(|item| {
                let style = TextStyleRange::at(ranges, item.source).unwrap_or(base);
                combine(style, item.style)
            })
            .reduce(TextStyle::intersection);
    }
    text.chars()
        .enumerate()
        .take(selection.end)
        .skip(selection.start)
        .filter(|(_, character)| !character.is_whitespace())
        .map(|(offset, _)| TextStyleRange::at(ranges, offset).unwrap_or(base))
        .reduce(TextStyle::intersection)
}

/// Toggles a style in literal text without moving any text offsets.
pub fn toggle_stored_style(
    text: &str,
    selection: Range<usize>,
    marker: &str,
    base: TextStyle,
    ranges: &[TextStyleRange],
) -> Option<Vec<TextStyleRange>> {
    let marker = MARKERS.iter().position(|item| *item == marker)?;
    let common = selection_style(text, selection.clone(), base, ranges, false)?;
    let enable = !flags(common)[marker];
    let mut styles = Vec::new();
    for (offset, _) in text.chars().enumerate() {
        let mut style = TextStyleRange::at(ranges, offset).unwrap_or(base);
        if selection.contains(&offset) {
            *set(&mut style, marker) = enable;
        }
        if style != base {
            TextStyleRange::push(&mut styles, offset, offset + 1, style);
        }
    }
    Some(styles)
}

pub fn toggle(text: &str, start: usize, end: usize, marker: &str) -> (String, usize, usize) {
    toggle_with_styles(text, start, end, marker, TextStyle::default(), &[])
        .unwrap_or_else(|| (text.to_owned(), start, end))
}

/// Makes existing native styles editable while applying one selection change.
pub fn toggle_with_styles(
    text: &str,
    start: usize,
    end: usize,
    marker: &str,
    base: TextStyle,
    ranges: &[TextStyleRange],
) -> Option<(String, usize, usize)> {
    let marker = MARKERS.iter().position(|item| *item == marker)?;
    let mut characters = styled_chars(text);
    for item in &mut characters {
        let style = TextStyleRange::at(ranges, item.source).unwrap_or(base);
        item.style = combine(style, item.style);
    }
    let first = characters.partition_point(|item| item.source < start);
    let last = characters.partition_point(|item| item.source < end);
    if first >= last
        || characters[first..last]
            .iter()
            .all(|item| item.character.is_whitespace())
    {
        return None;
    }
    let selection = &mut characters[first..last];
    let enable = selection
        .iter()
        .any(|item| !item.character.is_whitespace() && !flags(item.style)[marker]);
    for item in selection {
        *set(&mut item.style, marker) = enable;
    }
    let visible: String = characters.iter().map(|item| item.character).collect();
    let (marked, offsets) = encode(characters);
    (plain_text(&marked) == visible).then(|| (marked, offsets[first].start, offsets[last - 1].end))
}

/// Projects editable markers to printable text for interchange and remaps text anchors.
pub fn project_document(document: &mut Document, keep_styles: bool) {
    let locks = lock_indices(document);
    for index in 0..document.paragraphs.len() {
        let base = document.paragraph_style(&document.paragraphs[index]);
        let paragraph = &mut document.paragraphs[index];
        if let Some(offsets) = project_paragraph(paragraph, base, keep_styles) {
            let offset = |source| offsets.partition_point(|index| *index < source);
            remap_document_anchors(document, &locks, index, offset);
        }
    }
}

/// Applies the writer's scene heading appearance to a newly imported screenplay.
pub fn normalize_scene_headings(document: &mut Document, preferences: &crate::WriterPreferences) {
    use crate::{Element, ParagraphFormatOverride};

    let heading_style = |style: &mut TextStyle| {
        style.bold = preferences.bold_scene_headings;
        style.underline = preferences.underline_scene_headings;
    };
    for definition in &mut document.element_definitions {
        if definition.kind() == Element::SceneHeading {
            heading_style(&mut definition.style);
            definition.space_before = f32::from(preferences.scene_heading_spacing);
        }
    }
    let locks = lock_indices(document);
    for index in 0..document.paragraphs.len() {
        let paragraph = &document.paragraphs[index];
        if paragraph.kind != Element::SceneHeading {
            continue;
        }
        let mut inherited = document.element_format_ref(paragraph).style;
        heading_style(&mut inherited);
        let paragraph = &mut document.paragraphs[index];
        heading_style(&mut paragraph.style);
        if paragraph.style == inherited {
            paragraph.style_override = false;
        }
        let base = if paragraph.style_override {
            paragraph.style
        } else {
            inherited
        };
        for range in &mut paragraph.style_ranges {
            heading_style(&mut range.style);
        }
        paragraph.style_ranges.retain(|range| range.style != base);
        if let Some(format) = &mut paragraph.format_override {
            format.space_before_centi_points = None;
            if *format == ParagraphFormatOverride::default() {
                paragraph.format_override = None;
            }
        }

        if !paragraph.text.contains(['*', '_']) {
            continue;
        }
        let mut characters = styled_chars(&paragraph.text);
        if characters
            .iter()
            .any(|item| item.style.bold || item.style.underline)
        {
            for item in &mut characters {
                item.style.bold = false;
                item.style.underline = false;
            }
            let (text, offsets) = encode(characters.clone());
            let end = text.chars().count();
            let offset = |source| {
                let index = characters.partition_point(|item| item.source < source);
                offsets.get(index).map_or(end, |range| range.start)
            };
            remap_text_offsets(paragraph, offset);
            paragraph.text = text;
            remap_document_anchors(document, &locks, index, offset);
        }
    }
}

/// Changes emphasis syntax while keeping the offsets of printable text anchors.
pub fn replace_markup(
    document: &mut Document,
    id: crate::Id,
    text: String,
) -> Result<(), crate::Error> {
    let index = document
        .index(id)
        .ok_or_else(|| crate::Error("Element not found".into()))?;
    let paragraph = &mut document.paragraphs[index];
    let previous = styled_chars(&paragraph.text);
    let next = styled_chars(&text);
    if previous
        .iter()
        .map(|item| item.character)
        .ne(next.iter().map(|item| item.character))
    {
        return Err(crate::Error("Formatting changed the printable text".into()));
    }
    let end = text.chars().count();
    let offset = |source| {
        if source == 0 {
            return 0;
        }
        let index = previous.partition_point(|item| item.source < source);
        next.get(index).map_or(end, |item| item.source)
    };
    remap_paragraph_anchors(paragraph, offset);
    paragraph.text = text;
    let locks = lock_indices(document);
    remap_document_anchors(document, &locks, index, offset);
    Ok(())
}

fn lock_indices(document: &Document) -> std::collections::HashMap<crate::Id, Vec<usize>> {
    let mut indices = std::collections::HashMap::<_, Vec<_>>::new();
    for (index, lock) in document.locked_pages.iter().enumerate() {
        indices.entry(lock.paragraph).or_default().push(index);
    }
    indices
}

fn remap_document_anchors(
    document: &mut Document,
    locks: &std::collections::HashMap<crate::Id, Vec<usize>>,
    index: usize,
    offset: impl Fn(usize) -> usize,
) {
    let id = document.paragraphs[index].id;
    for &index in locks.get(&id).into_iter().flatten() {
        let lock = &mut document.locked_pages[index];
        lock.offset = offset(lock.offset);
    }
    if let Some(cursor) = &mut document.saved_cursor_position
        && cursor.paragraph == id
    {
        cursor.offset = offset(cursor.offset);
    }
}

fn remap_paragraph_anchors(paragraph: &mut Paragraph, offset: impl Fn(usize) -> usize) {
    for range in &mut paragraph.revision_ranges {
        range.start = offset(range.start);
        range.end = offset(range.end);
    }
    paragraph
        .revision_ranges
        .retain(|range| range.start < range.end);
    for mark in &mut paragraph.deletion_marks {
        mark.offset = offset(mark.offset);
    }
    paragraph.deletion_marks.dedup();
}

/// Remaps character-based annotations when import formatting changes the stored text.
pub fn remap_text_offsets(paragraph: &mut Paragraph, offset: impl Fn(usize) -> usize) {
    remap_paragraph_anchors(paragraph, &offset);
    for range in &mut paragraph.style_ranges {
        range.start = offset(range.start);
        range.end = offset(range.end);
    }
    paragraph
        .style_ranges
        .retain(|range| range.start < range.end);
}

/// Projects markup to printable text and style ranges for a format such as FDX.
fn project_paragraph(
    paragraph: &mut Paragraph,
    base: TextStyle,
    keep_styles: bool,
) -> Option<Vec<usize>> {
    if !may_contain(&paragraph.text) {
        return None;
    }
    let characters = styled_chars(&paragraph.text);
    if characters.len() == paragraph.text.chars().count() {
        return None;
    }

    let mut styles = Vec::new();
    let mut text = String::with_capacity(paragraph.text.len());
    let mut offsets = Vec::with_capacity(characters.len());
    for (index, item) in characters.into_iter().enumerate() {
        if keep_styles {
            let original = TextStyleRange::at(&paragraph.style_ranges, item.source).unwrap_or(base);
            let style = combine(original, item.style);
            if style != base {
                TextStyleRange::push(&mut styles, index, index + 1, style);
            }
        }
        text.push(item.character);
        offsets.push(item.source);
    }

    let offset = |source| offsets.partition_point(|index| *index < source);
    remap_paragraph_anchors(paragraph, offset);
    if let [range] = styles.as_slice()
        && range.start == 0
        && range.end == offsets.len()
    {
        paragraph.style = range.style;
        paragraph.style_override = true;
        paragraph.style_ranges.clear();
    } else {
        paragraph.style_ranges = styles;
        paragraph.style = base;
    }
    paragraph.text = text;
    Some(offsets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn underlining_part_of_a_word_preserves_literal_identifiers() {
        let original = "abcdef snake_case_name";
        let (marked, start, end) = toggle(original, 1, 3, "_");
        assert_eq!(plain_text(&marked), original);
        assert!(selection_has_style(&marked, start, end, "_"));
        let (plain, _, _) = toggle(&marked, start, end, "_");
        assert_eq!(plain_text(&plain), original);
        assert!(
            styled_chars(&plain)
                .iter()
                .all(|item| !item.style.underline)
        );
    }

    #[test]
    fn editable_emphasis_remaps_revision_lock_and_cursor_offsets() {
        let mut document = Document::default();
        let p = &mut document.paragraphs[0];
        let id = p.id;
        p.text = "Élan now".into();
        p.style = TextStyle {
            bold: true,
            ..Default::default()
        };
        p.style_override = true;
        p.revision_ranges.push(crate::RevisionRange {
            start: 5,
            end: 8,
            revision: 2,
        });
        document.locked_pages.push(crate::LockedPage {
            paragraph: id,
            offset: 5,
            label: "2".into(),
            level: 0,
        });
        document.saved_cursor_position = Some(crate::SavedCursorPosition {
            paragraph: id,
            offset: 5,
        });

        mark_imported_document(&mut document);
        assert_eq!(document.paragraphs[0].text, "**Élan now**");
        assert_eq!(document.locked_pages[0].offset, 7);
        assert!(replace_markup(&mut document, id, "*Élan* now".into()).is_ok());
        assert_eq!(document.locked_pages[0].offset, 7);
        project_document(&mut document, true);
        assert_eq!(document.paragraphs[0].text, "Élan now");
        assert_eq!(document.locked_pages[0].offset, 5);
        assert_eq!(
            document
                .saved_cursor_position
                .map(|position| position.offset),
            Some(5)
        );
        assert_eq!(document.paragraphs[0].revision_ranges[0].start, 5);
        assert_eq!(document.paragraphs[0].revision_ranges[0].end, 8);
    }
}
