//! Byte-oriented RTF reader used for screenplay imports.
//!
//! RTF groups carry scoped state. This reader keeps that state on a bounded stack, decodes
//! character bytes using the active code page, and skips non-body destinations before screenplay
//! classification. It deliberately maps RTF paragraphs into Scrupulous's paragraph model rather
//! than attempting to retain arbitrary Word layout.

use crate::{Error, Result};
use encoding_rs::{Encoding, WINDOWS_1252};
use scrupulous_studio_doc::{
    Document, Element, MAX_FILE_BYTES, MAX_PARAGRAPHS, Paper, Paragraph, TextStyle, TextStyleRange,
};
use std::collections::HashMap;

const MAX_GROUP_DEPTH: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Destination {
    Body,
    Info,
    FontTable,
    StyleSheet,
    Skip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InfoField {
    Title,
    Author,
}

#[derive(Clone, Copy)]
struct State {
    destination: Destination,
    info_field: Option<InfoField>,
    bold: bool,
    italic: bool,
    underline: bool,
    strikethrough: bool,
    caps: bool,
    hidden: bool,
    centered: bool,
    right_aligned: bool,
    left_indent: i32,
    right_indent: i32,
    unicode_fallback: usize,
    code_page: u16,
    default_font: i32,
    font: Option<i32>,
    font_entry: Option<i32>,
    font_code_page: Option<u16>,
    style_entry: Option<i32>,
    style: Option<i32>,
    fallback_remaining: usize,
}

impl Default for State {
    fn default() -> Self {
        Self {
            destination: Destination::Body,
            info_field: None,
            bold: false,
            italic: false,
            underline: false,
            strikethrough: false,
            caps: false,
            hidden: false,
            centered: false,
            right_aligned: false,
            left_indent: 0,
            right_indent: 0,
            // `\ucN` says how many legacy characters follow each `\uN` escape;
            // the default RTF value is one fallback character.
            unicode_fallback: 1,
            code_page: 1252,
            default_font: 0,
            font: None,
            font_entry: None,
            font_code_page: None,
            style_entry: None,
            style: None,
            fallback_remaining: 0,
        }
    }
}

#[derive(Clone, Copy)]
struct ParagraphFormat {
    left_indent: i32,
    right_indent: i32,
    centered: bool,
    right_aligned: bool,
    style: Option<i32>,
}

impl From<State> for ParagraphFormat {
    fn from(state: State) -> Self {
        Self {
            left_indent: state.left_indent,
            right_indent: state.right_indent,
            centered: state.centered,
            right_aligned: state.right_aligned,
            style: state.style,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RunEncoding {
    RtfCodePage,
    Utf8String,
}

struct Reader<'a> {
    bytes: &'a [u8],
    index: usize,
    string_input: bool,
    root_closed: bool,
    state: State,
    stack: Vec<State>,
    group_first_word: Vec<bool>,
    starred_destination: bool,
    text_bytes: Vec<u8>,
    text_encoding: Option<RunEncoding>,
    paragraph: String,
    paragraph_style: TextStyle,
    paragraph_styles: Vec<TextStyleRange>,
    paragraph_offset: usize,
    paragraph_caps: bool,
    paragraph_format: Option<ParagraphFormat>,
    font_name: String,
    style_name: String,
    font_code_pages: HashMap<i32, u16>,
    styles: HashMap<i32, String>,
    page_width: Option<i32>,
    page_height: Option<i32>,
    info_title: String,
    info_author: String,
    pending_high_surrogate: Option<u16>,
    previous_character: bool,
    previous_parenthetical: bool,
    document: Document,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8], string_input: bool) -> Self {
        let mut document = Document::default();
        document.paragraphs.clear();
        Self {
            bytes,
            index: 0,
            string_input,
            root_closed: false,
            state: State::default(),
            stack: Vec::new(),
            group_first_word: Vec::new(),
            starred_destination: false,
            text_bytes: Vec::new(),
            text_encoding: None,
            paragraph: String::new(),
            paragraph_style: TextStyle::default(),
            paragraph_styles: Vec::new(),
            paragraph_offset: 0,
            paragraph_caps: false,
            paragraph_format: None,
            font_name: String::new(),
            style_name: String::new(),
            font_code_pages: HashMap::new(),
            styles: HashMap::new(),
            page_width: None,
            page_height: None,
            info_title: String::new(),
            info_author: String::new(),
            pending_high_surrogate: None,
            previous_character: false,
            previous_parenthetical: false,
            document,
        }
    }

    fn parse(mut self) -> Result<Document> {
        if self.bytes.len() > MAX_FILE_BYTES {
            return Err(Error::Invalid("RTF file exceeds 16 MiB".into()));
        }
        if self.bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
            self.index = 3;
        }
        while self.index < self.bytes.len() && self.bytes[self.index].is_ascii_whitespace() {
            self.index += 1;
        }
        if !self
            .bytes
            .get(self.index..)
            .is_some_and(|bytes| bytes.starts_with(b"{\\rtf"))
        {
            return Err(Error::Invalid("Input is not an RTF document".into()));
        }

        while let Some(&byte) = self.bytes.get(self.index) {
            if self.root_closed {
                if byte.is_ascii_whitespace() || byte == 0 {
                    self.index += 1;
                    continue;
                }
                return Err(Error::Invalid(
                    "Unexpected data after the RTF root group".into(),
                ));
            }
            match byte {
                b'{' => self.open_group()?,
                b'}' => self.close_group()?,
                b'\\' => self.control()?,
                b'\r' | b'\n' | 0 => self.index += 1,
                _ => {
                    let encoding = self.raw_run_encoding();
                    self.append_run_byte(byte, encoding)?;
                }
            }
        }
        self.flush_text_run()?;
        if !self.stack.is_empty() {
            return Err(Error::Invalid("RTF document has an unclosed group".into()));
        }
        if let Some(high) = self.pending_high_surrogate.take() {
            let _ = high;
            self.append_character('\u{fffd}');
        }
        self.flush_paragraph()?;
        if self.document.paragraphs.is_empty() {
            let id = self.document.allocate_id()?;
            self.document
                .paragraphs
                .push(Paragraph::new(id, Element::Action, ""));
        }
        if !self.info_title.trim().is_empty() {
            self.document.title_page.title = self.info_title.trim().to_owned();
        }
        if !self.info_author.trim().is_empty() {
            self.document.title_page.author = self.info_author.trim().to_owned();
        }
        self.apply_paper_size();
        crate::text::classify_imported_screenplay(&mut self.document);
        Ok(self.document)
    }

    fn raw_run_encoding(&self) -> RunEncoding {
        if self.string_input {
            RunEncoding::Utf8String
        } else {
            RunEncoding::RtfCodePage
        }
    }

    fn append_run_byte(&mut self, byte: u8, encoding: RunEncoding) -> Result<()> {
        if self
            .text_encoding
            .is_some_and(|current| current != encoding)
        {
            self.flush_text_run()?;
        }
        self.text_encoding = Some(encoding);
        self.text_bytes.push(byte);
        self.mark_group_word();
        self.index += 1;
        Ok(())
    }

    fn open_group(&mut self) -> Result<()> {
        self.flush_text_run()?;
        if self.stack.len() >= MAX_GROUP_DEPTH {
            return Err(Error::Invalid("RTF nesting exceeds 512 groups".into()));
        }
        self.stack.push(self.state);
        self.group_first_word.push(true);
        self.starred_destination = false;
        self.index += 1;
        Ok(())
    }

    fn close_group(&mut self) -> Result<()> {
        self.flush_text_run()?;
        let Some(state) = self.stack.pop() else {
            return Err(Error::Invalid(
                "RTF document has an unmatched closing brace".into(),
            ));
        };
        self.state = state;
        self.root_closed = self.stack.is_empty();
        let _ = self.group_first_word.pop();
        self.starred_destination = false;
        self.index += 1;
        Ok(())
    }

    fn control(&mut self) -> Result<()> {
        let Some(&next) = self.bytes.get(self.index + 1) else {
            return Err(Error::Invalid(
                "RTF document ends after a control marker".into(),
            ));
        };
        if next.is_ascii_alphabetic() {
            let start = self.index + 1;
            let mut end = start;
            while self.bytes.get(end).is_some_and(u8::is_ascii_alphabetic) {
                end += 1;
            }
            let word = std::str::from_utf8(&self.bytes[start..end])
                .map_err(|_| Error::Invalid("RTF control word is not ASCII".into()))?;
            let negative = self.bytes.get(end) == Some(&b'-');
            let digit_start = end + if negative { 1 } else { 0 };
            let mut number_end = digit_start;
            while self.bytes.get(number_end).is_some_and(u8::is_ascii_digit) {
                number_end += 1;
            }
            let number = if number_end > digit_start {
                std::str::from_utf8(&self.bytes[digit_start..number_end])
                    .ok()
                    .and_then(|text| text.parse::<i32>().ok())
            } else {
                None
            };
            let number = if negative {
                number.map(i32::saturating_neg)
            } else {
                number
            };
            self.index = number_end;
            if self.bytes.get(self.index) == Some(&b' ') {
                self.index += 1;
            }
            self.flush_text_run()?;
            if word == "bin" {
                let count =
                    number.ok_or_else(|| Error::Invalid("RTF binary length is invalid".into()))?;
                if count < 0 {
                    return Err(Error::Invalid("RTF binary length is negative".into()));
                }
                let end = self
                    .index
                    .checked_add(count as usize)
                    .filter(|end| *end <= self.bytes.len())
                    .ok_or_else(|| Error::Invalid("RTF binary payload is truncated".into()))?;
                self.index = end;
                self.mark_group_word();
                return Ok(());
            }
            self.control_word(word, number)?;
            return Ok(());
        }

        self.index += 2;
        if next != b'\'' {
            self.flush_text_run()?;
        }
        match next {
            b'\'' => {
                let end = self
                    .index
                    .checked_add(2)
                    .filter(|end| *end <= self.bytes.len())
                    .ok_or_else(|| Error::Invalid("RTF hex escape is truncated".into()))?;
                let text = std::str::from_utf8(&self.bytes[self.index..end])
                    .map_err(|_| Error::Invalid("RTF hex escape is invalid".into()))?;
                let value = u8::from_str_radix(text, 16)
                    .map_err(|_| Error::Invalid("RTF hex escape is invalid".into()))?;
                self.index = end;
                if matches!(
                    self.state.destination,
                    Destination::FontTable | Destination::StyleSheet
                ) {
                    self.flush_text_run()?;
                    let character = self
                        .decode_bytes(&[value], RunEncoding::RtfCodePage)
                        .chars()
                        .next()
                        .unwrap_or('\u{fffd}');
                    self.append_escaped_character(character);
                } else {
                    self.append_encoded_byte(value)?;
                }
            }
            b'*' => {
                if self.group_first_word.last().copied().unwrap_or(false) {
                    self.starred_destination = true;
                }
            }
            b'\\' | b'{' | b'}' => self.append_escaped_character(next as char),
            b'~' => self.append_character('\u{00a0}'),
            b'_' => self.append_character('\u{2011}'),
            b'-' => self.append_character('\u{00ad}'),
            b'\n' | b'\r' => self.append_character(' '),
            _ => {}
        }
        if next != b'*' {
            self.mark_group_word();
        }
        Ok(())
    }

    fn mark_group_word(&mut self) {
        if let Some(first) = self.group_first_word.last_mut() {
            *first = false;
        }
    }

    fn control_word(&mut self, word: &str, number: Option<i32>) -> Result<()> {
        let first_in_group = self.group_first_word.last().copied().unwrap_or(false);
        if first_in_group && self.state.destination != Destination::Skip {
            match word {
                "fonttbl" => self.state.destination = Destination::FontTable,
                "stylesheet" => self.state.destination = Destination::StyleSheet,
                "info" => self.state.destination = Destination::Info,
                "title" if self.state.destination == Destination::Info => {
                    self.state.info_field = Some(InfoField::Title)
                }
                "author" if self.state.destination == Destination::Info => {
                    self.state.info_field = Some(InfoField::Author)
                }
                "colortbl" | "pict" | "object" | "shppict" | "nonshppict" | "header"
                | "headerf" | "headerl" | "headerr" | "footer" | "footerf" | "footerl"
                | "footerr" | "filetbl" | "listtable" | "listoverridetable" | "listtext"
                | "pntext" | "generator" | "revtbl" | "footnote" | "annotation" | "fldinst"
                | "xmlnstbl" | "themedata" | "datastore" => {
                    self.state.destination = Destination::Skip
                }
                _ if self.starred_destination => self.state.destination = Destination::Skip,
                _ => {}
            }
            self.starred_destination = false;
        }
        self.mark_group_word();

        if self.state.destination == Destination::Skip {
            return Ok(());
        }

        if word == "u" {
            self.unicode_unit(number);
            return Ok(());
        }
        if word == "uc" {
            self.state.unicode_fallback = number.unwrap_or(1).clamp(0, 1024) as usize;
            return Ok(());
        }

        if self.state.destination == Destination::FontTable {
            match word {
                "f" => self.state.font_entry = number,
                "fcharset" => self.state.font_code_page = number.and_then(font_charset_code_page),
                "cpg" => self.state.font_code_page = number.and_then(valid_code_page),
                _ => {}
            }
            return Ok(());
        }
        if self.state.destination == Destination::StyleSheet {
            if word == "s" {
                self.state.style_entry = number;
            }
            return Ok(());
        }
        if self.state.destination == Destination::Info {
            match word {
                "ansicpg" => {
                    if let Some(code_page) = number.and_then(valid_code_page) {
                        self.state.code_page = code_page;
                    }
                }
                "line" => self.append_character('\n'),
                "tab" => self.append_character('\t'),
                _ => {}
            }
            return Ok(());
        }

        match word {
            "ansi" => self.state.code_page = 1252,
            "mac" => self.state.code_page = 10000,
            "pc" => self.state.code_page = 437,
            "pca" => self.state.code_page = 850,
            "ansicpg" => {
                if let Some(code_page) = number.and_then(valid_code_page) {
                    self.state.code_page = code_page;
                }
            }
            "deff" => {
                if let Some(font) = number {
                    self.state.default_font = font;
                }
            }
            "f" => self.state.font = number,
            "cpg" if self.state.destination == Destination::Body => {
                if let Some(code_page) = number.and_then(valid_code_page) {
                    self.state.code_page = code_page;
                }
            }
            "paperw" => self.page_width = number,
            "paperh" => self.page_height = number,
            "landscape" | "lndscpsxn" => {}
            "par" | "sect" => {
                self.flush_paragraph()?;
            }
            "line" | "softline" => self.append_character('\n'),
            "tab" => self.append_character('\t'),
            "cell" | "nestcell" => self.append_character('\t'),
            "row" | "nestrow" => {
                while self.paragraph.ends_with('\t') {
                    self.paragraph.pop();
                }
                self.flush_paragraph()?;
            }
            "page" | "softpage" => {
                self.flush_paragraph()?;
                if self.state.destination == Destination::Body {
                    if self.document.paragraphs.len() >= MAX_PARAGRAPHS {
                        return Err(Error::Invalid("RTF contains too many paragraphs".into()));
                    }
                    let id = self.document.allocate_id()?;
                    self.document
                        .paragraphs
                        .push(Paragraph::new(id, Element::PageBreak, ""));
                }
            }
            "b" => self.state.bold = number != Some(0),
            "i" => self.state.italic = number != Some(0),
            "ul" | "uldb" | "ulw" => self.state.underline = number != Some(0),
            "ulnone" => self.state.underline = false,
            "strike" | "striked" | "strikethrough" => self.state.strikethrough = number != Some(0),
            "caps" | "scaps" => self.state.caps = number != Some(0),
            "v" => self.state.hidden = number != Some(0),
            "plain" => {
                self.state.bold = false;
                self.state.italic = false;
                self.state.underline = false;
                self.state.strikethrough = false;
                self.state.caps = false;
                self.state.hidden = false;
                self.state.font = None;
            }
            "pard" => {
                self.flush_paragraph()?;
                self.state.centered = false;
                self.state.right_aligned = false;
                self.state.left_indent = 0;
                self.state.right_indent = 0;
                self.state.style = None;
            }
            "qc" => {
                self.state.centered = true;
                self.state.right_aligned = false;
            }
            "qr" => {
                self.state.centered = false;
                self.state.right_aligned = true;
            }
            "ql" | "qj" => {
                self.state.centered = false;
                self.state.right_aligned = false;
            }
            "li" => self.state.left_indent = number.unwrap_or(0),
            "ri" => self.state.right_indent = number.unwrap_or(0),
            "s" => self.state.style = number,
            _ => {}
        }
        Ok(())
    }

    fn unicode_unit(&mut self, number: Option<i32>) {
        let Some(number) = number else { return };
        let unit = number as i16 as u16;
        if (0xd800..=0xdbff).contains(&unit) {
            if let Some(previous) = self.pending_high_surrogate.replace(unit) {
                let _ = previous;
                self.append_character('\u{fffd}');
            }
        } else if (0xdc00..=0xdfff).contains(&unit) {
            if let Some(high) = self.pending_high_surrogate.take() {
                let scalar =
                    0x10000 + ((u32::from(high) - 0xd800) << 10) + (u32::from(unit) - 0xdc00);
                self.append_character(char::from_u32(scalar).unwrap_or('\u{fffd}'));
            } else {
                self.append_character('\u{fffd}');
            }
        } else {
            if self.pending_high_surrogate.take().is_some() {
                self.append_character('\u{fffd}');
            }
            self.append_character(char::from_u32(u32::from(unit)).unwrap_or('\u{fffd}'));
        }
        self.state.fallback_remaining = self.state.unicode_fallback;
    }

    fn append_character(&mut self, character: char) {
        if self.state.fallback_remaining > 0 {
            self.state.fallback_remaining -= 1;
            return;
        }
        match self.state.destination {
            Destination::Body => {
                if self.state.hidden {
                    return;
                }
                if self.paragraph_format.is_none() {
                    self.paragraph_format = Some(self.state.into());
                }
                self.paragraph_caps |= self.state.caps;
                let style = TextStyle {
                    bold: self.state.bold,
                    italic: self.state.italic,
                    underline: self.state.underline,
                    strikethrough: self.state.strikethrough,
                    highlight: false,
                };
                self.paragraph_style =
                    scrupulous_studio_doc::emphasis::combine(self.paragraph_style, style);
                TextStyleRange::push(
                    &mut self.paragraph_styles,
                    self.paragraph_offset,
                    self.paragraph_offset + 1,
                    style,
                );
                self.paragraph_offset += 1;
                self.paragraph.push(character);
            }
            Destination::Info => match self.state.info_field {
                Some(InfoField::Title) => self.info_title.push(character),
                Some(InfoField::Author) => self.info_author.push(character),
                None => {}
            },
            Destination::FontTable => {
                if character == ';' {
                    self.commit_font();
                } else {
                    self.font_name.push(character);
                }
            }
            Destination::StyleSheet => {
                if character == ';' {
                    self.commit_style();
                } else {
                    self.style_name.push(character);
                }
            }
            Destination::Skip => {}
        }
    }

    fn append_escaped_character(&mut self, character: char) {
        self.append_character(character);
    }

    fn append_encoded_byte(&mut self, byte: u8) -> Result<()> {
        if self
            .text_encoding
            .is_some_and(|current| current != RunEncoding::RtfCodePage)
        {
            self.flush_text_run()?;
        }
        self.text_encoding = Some(RunEncoding::RtfCodePage);
        self.text_bytes.push(byte);
        Ok(())
    }

    fn commit_font(&mut self) {
        let name = std::mem::take(&mut self.font_name).trim().to_owned();
        if let Some(id) = self.state.font_entry
            && !name.is_empty()
        {
            if let Some(code_page) = self.state.font_code_page {
                self.font_code_pages.insert(id, code_page);
            }
        }
        self.state.font_entry = None;
        self.state.font_code_page = None;
    }

    fn commit_style(&mut self) {
        let name = std::mem::take(&mut self.style_name).trim().to_owned();
        if let Some(id) = self.state.style_entry
            && !name.is_empty()
        {
            self.styles.insert(id, name);
        }
        self.state.style_entry = None;
    }

    fn flush_text_run(&mut self) -> Result<()> {
        if self.text_bytes.is_empty() {
            self.text_encoding = None;
            return Ok(());
        }
        let bytes = std::mem::take(&mut self.text_bytes);
        let encoding = self
            .text_encoding
            .take()
            .unwrap_or(RunEncoding::RtfCodePage);
        let text = self.decode_bytes(&bytes, encoding);
        for character in text.chars() {
            self.append_character(character);
        }
        Ok(())
    }

    fn decode_bytes(&self, bytes: &[u8], encoding: RunEncoding) -> String {
        if encoding == RunEncoding::Utf8String {
            return String::from_utf8_lossy(bytes).into_owned();
        }
        let code_page = self.active_code_page();
        let encoding = code_page_encoding(code_page);
        encoding.decode_without_bom_handling(bytes).0.into_owned()
    }

    fn active_code_page(&self) -> u16 {
        if self.state.destination == Destination::FontTable
            && let Some(code_page) = self.state.font_code_page
        {
            return code_page;
        }
        let font = self.state.font.unwrap_or(self.state.default_font);
        self.font_code_pages
            .get(&font)
            .copied()
            .unwrap_or(self.state.code_page)
    }

    fn flush_paragraph(&mut self) -> Result<()> {
        let trimmed = self.paragraph.trim_matches([' ', '\r', '\n']);
        if trimmed.is_empty() || trimmed == "#" {
            self.reset_paragraph();
            return Ok(());
        }
        let format = self.paragraph_format.unwrap_or_else(|| self.state.into());
        let style_kind = format
            .style
            .and_then(|id| self.styles.get(&id))
            .and_then(|name| style_element(name));
        let kind = style_kind.unwrap_or_else(|| {
            classify_paragraph(
                trimmed,
                format,
                self.paragraph_caps,
                self.previous_character,
                self.previous_parenthetical,
            )
        });
        match kind {
            Element::SceneHeading
            | Element::Transition
            | Element::Centered
            | Element::Action
            | Element::General => {
                self.previous_character = false;
                self.previous_parenthetical = false;
            }
            Element::Character => {
                self.previous_character = true;
                self.previous_parenthetical = false;
            }
            Element::Parenthetical => {
                self.previous_character = false;
                self.previous_parenthetical = true;
            }
            Element::Dialogue => {
                self.previous_character = false;
                self.previous_parenthetical = false;
            }
            _ => {
                self.previous_character = false;
                self.previous_parenthetical = false;
            }
        }
        if self.document.paragraphs.len() >= MAX_PARAGRAPHS {
            return Err(Error::Invalid("RTF contains too many paragraphs".into()));
        }
        let id = self.document.allocate_id()?;
        let mut paragraph = Paragraph::new(id, kind, trimmed);
        let leading_spaces =
            self.paragraph.len() - self.paragraph.trim_start_matches([' ', '\r', '\n']).len();
        let visible = leading_spaces..leading_spaces + trimmed.chars().count();
        let mut style = self.paragraph_style;
        style.bold |= kind == Element::SceneHeading;
        paragraph.style_ranges = self
            .paragraph_styles
            .iter()
            .filter_map(|range| {
                let mut range = range.clipped(visible.clone(), 0)?;
                range.style.bold |= kind == Element::SceneHeading;
                (range.style != style).then_some(range)
            })
            .collect();
        paragraph.style_override = style != paragraph.style || !paragraph.style_ranges.is_empty();
        paragraph.style = style;
        self.document.paragraphs.push(paragraph);
        self.reset_paragraph();
        Ok(())
    }

    fn reset_paragraph(&mut self) {
        self.paragraph.clear();
        self.paragraph_style = TextStyle::default();
        self.paragraph_styles.clear();
        self.paragraph_offset = 0;
        self.paragraph_caps = false;
        self.paragraph_format = None;
    }

    fn apply_paper_size(&mut self) {
        let (Some(width), Some(height)) = (self.page_width, self.page_height) else {
            return;
        };
        if width <= 0 || height <= 0 {
            return;
        }
        let width_points = width as f32 / 20.0;
        let height_points = height as f32 / 20.0;
        let (portrait_width, portrait_height) = (
            width_points.min(height_points),
            width_points.max(height_points),
        );
        if let Some(paper) = Paper::from_points(portrait_width, portrait_height) {
            let (expected_width, expected_height) = paper.size();
            let width_error = (portrait_width - expected_width).abs() / expected_width;
            let height_error = (portrait_height - expected_height).abs() / expected_height;
            if width_error < 0.02 && height_error < 0.02 {
                self.document.paper = paper;
            }
        }
    }
}

/// Import RTF that has already been decoded as UTF-8 text (used for RTF embedded in XML).
pub(super) fn read_string(rtf: &str) -> Result<Document> {
    Reader::new(rtf.as_bytes(), true).parse()
}

/// Import an RTF file without decoding its byte stream before reading `\ansicpg` and font charsets.
pub fn read_bytes(bytes: &[u8]) -> Result<Document> {
    // Keep bytes intact until the parser sees `\ansicpg` and font charset controls;
    // decoding the file up front would lose which code page applies to each run.
    Reader::new(bytes, false).parse()
}

fn valid_code_page(number: i32) -> Option<u16> {
    u16::try_from(number).ok().filter(|number| *number > 0)
}

fn font_charset_code_page(charset: i32) -> Option<u16> {
    let code_page = match charset {
        0 | 1 => return None,
        77 => 10000,
        128 => 932,
        129 => 949,
        134 => 936,
        136 => 950,
        161 => 1253,
        162 => 1254,
        163 => 1258,
        177 => 1255,
        178 => 1256,
        186 => 1257,
        204 => 1251,
        222 => 874,
        238 => 1250,
        _ => return None,
    };
    Some(code_page)
}

fn code_page_encoding(code_page: u16) -> &'static Encoding {
    let label = match code_page {
        65001 => "utf-8",
        932 => "shift_jis",
        936 => "gbk",
        949 => "euc-kr",
        950 => "big5",
        10000 => "macintosh",
        874 => "windows-874",
        1250..=1258 => {
            return encoding_rs::Encoding::for_label(format!("windows-{code_page}").as_bytes())
                .unwrap_or(WINDOWS_1252);
        }
        866 => "ibm866",
        _ => "windows-1252",
    };
    Encoding::for_label(label.as_bytes()).unwrap_or(WINDOWS_1252)
}

fn style_element(name: &str) -> Option<Element> {
    let name = name.to_ascii_lowercase();
    if name.contains("scene heading") || name.contains("slugline") {
        Some(Element::SceneHeading)
    } else if name.contains("parenthetical") || name.contains("wryly") {
        Some(Element::Parenthetical)
    } else if name.contains("character") || name.contains("dialogue cue") || name == "cue" {
        Some(Element::Character)
    } else if name.contains("transition") {
        Some(Element::Transition)
    } else if name.contains("dialogue") || name.contains("speech") {
        Some(Element::Dialogue)
    } else if name.contains("center") {
        Some(Element::Centered)
    } else if name.contains("action") || name.contains("description") {
        Some(Element::Action)
    } else {
        None
    }
}

fn classify_paragraph(
    text: &str,
    format: ParagraphFormat,
    caps: bool,
    previous_character: bool,
    previous_parenthetical: bool,
) -> Element {
    if is_scene_heading(text) {
        Element::SceneHeading
    } else if format.left_indent >= 4500
        || format.right_indent >= 4500
        || format.right_aligned
        || is_transition(text)
    {
        Element::Transition
    } else if text.starts_with('(')
        && text.ends_with(')')
        && (previous_character
            || previous_parenthetical
            || (1800..=3000).contains(&format.left_indent))
    {
        Element::Parenthetical
    } else if format.left_indent >= 2200 || caps {
        Element::Character
    } else if format.left_indent >= 900 || previous_character || previous_parenthetical {
        Element::Dialogue
    } else if format.centered {
        Element::Centered
    } else {
        Element::Action
    }
}

fn is_scene_heading(line: &str) -> bool {
    let mut clean = line.trim();
    if let Some((first_token, rest)) = clean.split_once(char::is_whitespace) {
        let token = first_token.trim_end_matches('.');
        if token
            .chars()
            .all(|ch| ch.is_ascii_digit() || ch.is_ascii_alphabetic())
            && token.chars().any(|ch| ch.is_ascii_digit())
        {
            clean = rest.trim();
        }
    }
    let upper = clean.to_ascii_uppercase();
    [
        "INT.",
        "EXT.",
        "INT ",
        "EXT ",
        "INT/EXT",
        "EXT/INT",
        "I/E.",
        "I/E ",
        "EST.",
        "INT./EXT.",
        "EXT./INT.",
    ]
    .iter()
    .any(|prefix| upper.starts_with(prefix))
}

fn is_transition(line: &str) -> bool {
    let upper = line.trim().to_ascii_uppercase();
    upper.ends_with("TO:")
        || matches!(
            upper.as_str(),
            "FADE IN:"
                | "FADE OUT."
                | "FADE TO BLACK."
                | "CUT TO BLACK."
                | "DISSOLVE TO:"
                | "SMASH CUT TO:"
        )
}
