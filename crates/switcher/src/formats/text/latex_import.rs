//! Text-only LaTeX import for screenplay and novel documents.
//!
//! The reader understands Scrupulous's screenplay macros, common sectioning
//! commands, title pages, paragraphs and emphasis. It does not run TeX, load
//! packages, resolve includes, or evaluate arbitrary macros.
use crate::{Error, Result};
use scrupulous_studio_doc::{
    Document, DocumentKind, Element, MAX_FILE_BYTES, MAX_PARAGRAPHS, Paper, Paragraph, TextStyle,
    TitleAlignment, TitleField,
};

pub fn read(source: &str) -> Result<Document> {
    if source.len() > MAX_FILE_BYTES {
        return Err(Error::Invalid("LaTeX input exceeds 16 MiB".into()));
    }
    let normalized = source
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let (preamble, body) = split_document(&normalized);
    // This is a bounded text reader, not a TeX engine: the document class and familiar commands
    // select the model, while arbitrary package code and macro expansion are intentionally ignored.
    let is_novel = preamble.to_ascii_lowercase().contains("{book}")
        || body.contains("\\chapter")
        || body.contains("\\part");
    let mut doc = if is_novel {
        Document::new_novel()
    } else {
        Document::default()
    };
    doc.paragraphs.clear();
    doc.next_id = 1;
    doc.title_page.title.clear();
    doc.include_title_page = false;
    doc.paper = parse_paper(preamble).unwrap_or(Paper::Letter);
    read_preamble_metadata(&mut doc, preamble);

    let mut parser = Parser {
        source: body,
        position: 0,
        inline_depth: 0,
    };
    while parser.position < parser.source.len() {
        parser.skip_space_and_comments();
        if parser.position >= parser.source.len() {
            break;
        }
        if let Some((name, starred)) = parser.peek_command() {
            if let Some(kind) = screenplay_macro(&name) {
                parser.take_command();
                let argument = parser.read_group_after_command()?;
                let (text, style) = inline_text(&argument);
                push(&mut doc, kind, text, style)?;
                continue;
            }
            match name.as_str() {
                "newpage" | "clearpage" | "pagebreak" => {
                    parser.take_command();
                    push(
                        &mut doc,
                        Element::PageBreak,
                        String::new(),
                        TextStyle::default(),
                    )?;
                    continue;
                }
                "chapter" | "part" | "section" | "subsection" | "paragraph" => {
                    parser.take_command();
                    parser.skip_optional_argument();
                    let text = parser.read_group_after_command()?;
                    let (text, style) = inline_text(&text);
                    if doc.kind == DocumentKind::Novel {
                        let definition = match name.as_str() {
                            "chapter" => "Chapter Title",
                            "part" => "Part Heading",
                            "section" => "Chapter Subtitle",
                            _ => "Chapter Subtitle",
                        };
                        push_novel(&mut doc, definition, text, style)?;
                    } else {
                        let kind = if is_scene_heading(&text) {
                            Element::SceneHeading
                        } else {
                            Element::Section
                        };
                        push(&mut doc, kind, text, style)?;
                    }
                    continue;
                }
                "begin" => {
                    parser.take_command();
                    let environment = parser.read_group_after_command()?.trim().to_owned();
                    let contents = parser.read_environment(&environment)?;
                    match environment.as_str() {
                        "titlepage" => read_title_page(&mut doc, &contents),
                        "quote" => {
                            let (text, style) = inline_text(&contents);
                            if doc.kind == DocumentKind::Novel {
                                push_novel(&mut doc, "Block Quote", text, style)?;
                            } else {
                                push(&mut doc, Element::Action, text, style)?;
                            }
                        }
                        "verse" => {
                            let (text, style) = inline_text(&contents);
                            if doc.kind == DocumentKind::Novel {
                                push_novel(&mut doc, "Poetry / Verse", text, style)?;
                            } else {
                                push(&mut doc, Element::Lyrics, text, style)?;
                            }
                        }
                        "center" => {
                            let (text, style) = inline_text(&contents);
                            if doc.kind == DocumentKind::Novel {
                                push_novel(&mut doc, "Scene Break", text, style)?;
                            } else {
                                push(&mut doc, Element::Centered, text, style)?;
                            }
                        }
                        "document" => {}
                        "itemize" | "enumerate" => {
                            let items = contents.split("\\item").collect::<Vec<_>>();
                            if items.len() == 1 {
                                let (text, style) = inline_text(&contents);
                                push(&mut doc, Element::Action, text, style)?;
                            } else {
                                for item in items.into_iter().skip(1) {
                                    let (text, style) = inline_text(item);
                                    if !text.is_empty() {
                                        push(
                                            &mut doc,
                                            Element::Action,
                                            format!("- {text}"),
                                            style,
                                        )?;
                                    }
                                }
                            }
                        }
                        _ => {
                            let (text, style) = inline_text(&contents);
                            push(&mut doc, Element::Action, text, style)?;
                        }
                    }
                    continue;
                }
                "end" => {
                    parser.take_command();
                    let _ = parser.read_group_after_command()?;
                    continue;
                }
                "maketitle" | "centering" | "raggedright" | "raggedleft" | "noindent" | "large"
                | "Large" | "Huge" | "vfill" | "hfill" => {
                    parser.take_command();
                    continue;
                }
                "vspace" | "hspace" => {
                    parser.take_command();
                    parser.skip_optional_star();
                    let _ = parser.read_group_after_command()?;
                    continue;
                }
                "par" => {
                    parser.take_command();
                    continue;
                }
                _ => {}
            }
            if starred {
                // The star is part of sectioning command syntax; for other
                // commands it is consumed by take_command and ignored.
            }
        }

        let paragraph = parser.read_paragraph();
        if !paragraph.trim().is_empty() {
            let (text, style) = inline_text(&paragraph);
            let kind = if is_scene_heading(&text) {
                Element::SceneHeading
            } else {
                Element::Action
            };
            if doc.kind == DocumentKind::Novel {
                let definition =
                    if paragraph.contains("\\centering") && paragraph.contains("\\Large") {
                        "Chapter Subtitle"
                    } else if paragraph.contains("\\raggedleft") {
                        "Attribution"
                    } else if paragraph.trim_start().starts_with("\\noindent") {
                        "First Paragraph"
                    } else {
                        "Body Text"
                    };
                push_novel(&mut doc, definition, text, style)?;
            } else {
                push(&mut doc, kind, text, style)?;
            }
        }
    }
    doc.validate()?;
    Ok(doc)
}

fn split_document(source: &str) -> (&str, &str) {
    let Some(start) = source.find("\\begin{document}") else {
        return (source, source);
    };
    let start_body = start + "\\begin{document}".len();
    let end = source[start_body..]
        .find("\\end{document}")
        .map_or(source.len(), |offset| start_body + offset);
    (&source[..start], &source[start_body..end])
}

fn read_preamble_metadata(doc: &mut Document, preamble: &str) {
    for (command, field) in [
        ("title", TitleField::Title),
        ("author", TitleField::Author),
        ("date", TitleField::DraftDate),
    ] {
        let needle = format!("\\{command}");
        if let Some(index) = preamble.find(&needle) {
            let mut parser = Parser {
                source: preamble,
                position: index + needle.len(),
                inline_depth: 0,
            };
            if let Ok(group) = parser.read_group_after_command() {
                let (text, style) = inline_text(&group);
                *doc.title_page.text_mut(field) = text;
                set_title_style(doc, field, style);
                doc.include_title_page = true;
            }
        }
    }
}

fn parse_paper(preamble: &str) -> Option<Paper> {
    let lower = preamble.to_ascii_lowercase();
    [
        ("a4paper", Paper::A4),
        ("legalpaper", Paper::Legal),
        ("a5paper", Paper::A5),
        ("b5paper", Paper::B5),
        ("letterpaper", Paper::Letter),
    ]
    .into_iter()
    .find_map(|(name, paper)| lower.contains(name).then_some(paper))
}

fn screenplay_macro(name: &str) -> Option<Element> {
    Some(match name {
        "SCSceneHeading" => Element::SceneHeading,
        "SCAction" => Element::Action,
        "SCCharacter" => Element::Character,
        "SCParenthetical" => Element::Parenthetical,
        "SCDialogue" => Element::Dialogue,
        "SCTransition" => Element::Transition,
        "SCShot" => Element::Shot,
        "SCCentered" => Element::Centered,
        "SCLyrics" => Element::Lyrics,
        "SCSection" => Element::Section,
        "SCSynopsis" => Element::Synopsis,
        _ => return None,
    })
}

fn read_title_page(doc: &mut Document, contents: &str) {
    doc.include_title_page = true;
    let mut parser = Parser {
        source: contents,
        position: 0,
        inline_depth: 0,
    };
    let mut screenplay_credit_or_source = 0;
    let mut novel_field = 0;
    let mut date_section = false;
    let mut marked_field = None;
    while parser.position < parser.source.len() {
        parser.skip_whitespace();
        if parser.position >= parser.source.len() {
            break;
        }
        if parser.peek_char() == Some('%') {
            let start = parser.position;
            while let Some(character) = parser.peek_char() {
                parser.position += character.len_utf8();
                if character == '\n' {
                    break;
                }
            }
            let comment = parser.source[start..parser.position].trim_end();
            if let Some(field) = [
                "% Scrupulous title field: ",
                "% Scrupulous-Studio title field: ",
                "% ScriptCraft title field: ",
            ]
            .into_iter()
            .find_map(|prefix| comment.strip_prefix(prefix))
            .and_then(title_field_from_name)
            {
                marked_field = Some(field);
            }
            continue;
        }
        if let Some((name, _)) = parser.peek_command() {
            if name == "vfill" {
                parser.take_command();
                date_section = true;
                continue;
            }
            if name == "vspace" {
                parser.take_command();
                parser.skip_optional_star();
                let _ = parser.read_group_after_command();
                continue;
            }
            parser.take_command();
            continue;
        }
        if parser.peek_char() == Some('{') {
            let Ok(group) = parser.read_group() else {
                break;
            };
            let (text, style) = inline_text(&group);
            if text.trim().is_empty() {
                continue;
            }
            let field = if let Some(field) = marked_field.take() {
                field
            } else if doc.kind == DocumentKind::Novel {
                let field = match novel_field {
                    0 => TitleField::Title,
                    1 => TitleField::Credit,
                    2 => TitleField::Author,
                    3 => TitleField::Source,
                    4 => TitleField::Contact,
                    _ => TitleField::DraftDate,
                };
                novel_field += 1;
                field
            } else if date_section {
                if doc.title_page.draft_date.is_empty() {
                    TitleField::DraftDate
                } else {
                    TitleField::Contact
                }
            } else if doc.title_page.title.is_empty() {
                TitleField::Title
            } else if screenplay_credit_or_source == 0 {
                screenplay_credit_or_source += 1;
                TitleField::Credit
            } else if screenplay_credit_or_source == 1 {
                screenplay_credit_or_source += 1;
                TitleField::Author
            } else {
                screenplay_credit_or_source += 1;
                TitleField::Source
            };
            *doc.title_page.text_mut(field) = text;
            set_title_style(doc, field, style);
            if let Some(alignment) = title_alignment_from_tex(&group) {
                set_title_alignment(doc, field, alignment);
            }
        } else {
            parser.position += parser.peek_char().map(char::len_utf8).unwrap_or(1);
        }
    }
}

fn set_title_style(doc: &mut Document, field: TitleField, style: TextStyle) {
    let mut format = doc.title_page.format(field);
    format.style = style;
    doc.title_page.set_format(field, format);
}

fn set_title_alignment(doc: &mut Document, field: TitleField, alignment: TitleAlignment) {
    let mut format = doc.title_page.format(field);
    format.alignment = alignment;
    doc.title_page.set_format(field, format);
}

fn title_field_from_name(name: &str) -> Option<TitleField> {
    Some(match name.trim() {
        "title" => TitleField::Title,
        "credit" => TitleField::Credit,
        "author" => TitleField::Author,
        "source" => TitleField::Source,
        "contact" => TitleField::Contact,
        "draft_date" => TitleField::DraftDate,
        _ => return None,
    })
}

fn title_alignment_from_tex(source: &str) -> Option<TitleAlignment> {
    if source.contains("\\centering") {
        Some(TitleAlignment::Center)
    } else if source.contains("\\raggedright") {
        Some(TitleAlignment::Left)
    } else if source.contains("\\raggedleft") {
        Some(TitleAlignment::Right)
    } else {
        None
    }
}

fn push(doc: &mut Document, kind: Element, text: String, style: TextStyle) -> Result<()> {
    if text.trim().is_empty() && kind != Element::PageBreak {
        return Ok(());
    }
    ensure_capacity(doc)?;
    let (text, scene_number) = split_scene_number(kind, text.trim());
    let mut paragraph = Paragraph::new(doc.allocate_id()?, kind, text);
    paragraph.scene_number = scene_number;
    paragraph.style = style;
    doc.paragraphs.push(paragraph);
    Ok(())
}

fn split_scene_number(kind: Element, text: &str) -> (&str, Option<String>) {
    if kind != Element::SceneHeading {
        return (text, None);
    }
    let Some((number, heading)) = text.split_once(char::is_whitespace) else {
        return (text, None);
    };
    let number = number.trim_matches(['[', ']', '(', ')', '.']);
    if !number.is_empty()
        && number
            .chars()
            .all(|character| character.is_ascii_alphanumeric())
        && is_scene_heading(heading)
    {
        (heading.trim_start(), Some(number.to_owned()))
    } else {
        (text, None)
    }
}

fn push_novel(doc: &mut Document, name: &str, text: String, style: TextStyle) -> Result<()> {
    if text.trim().is_empty() {
        return Ok(());
    }
    ensure_capacity(doc)?;
    let definition = doc
        .element_definitions
        .iter()
        .find(|definition| definition.name == name);
    let kind = definition.map_or(Element::Action, |definition| definition.kind());
    let mut paragraph = Paragraph::new(doc.allocate_id()?, kind, text.trim());
    paragraph.definition = Some(name.to_owned());
    paragraph.style = style;
    doc.paragraphs.push(paragraph);
    Ok(())
}

fn ensure_capacity(doc: &Document) -> Result<()> {
    if doc.paragraphs.len() >= MAX_PARAGRAPHS {
        return Err(Error::Invalid(
            "LaTeX contains more than 50,000 paragraphs".into(),
        ));
    }
    Ok(())
}

fn is_scene_heading(text: &str) -> bool {
    let upper = text.trim().to_ascii_uppercase();
    [
        "INT.",
        "EXT.",
        "EST.",
        "INT./EXT.",
        "INT/EXT.",
        "EXT./INT.",
        "I/E.",
    ]
    .iter()
    .any(|prefix| upper.starts_with(prefix))
}

fn inline_text(source: &str) -> (String, TextStyle) {
    inline_text_at_depth(source, 0)
}

fn inline_text_at_depth(source: &str, depth: usize) -> (String, TextStyle) {
    let mut parser = Parser {
        source,
        position: 0,
        inline_depth: depth,
    };
    parser.read_inline()
}

struct Parser<'a> {
    source: &'a str,
    position: usize,
    inline_depth: usize,
}

impl Parser<'_> {
    fn peek_char(&self) -> Option<char> {
        self.source.get(self.position..)?.chars().next()
    }

    fn peek_command(&self) -> Option<(String, bool)> {
        if self.peek_char()? != '\\' {
            return None;
        }
        let mut offset = self.position + 1;
        let rest = self.source.get(offset..)?;
        let mut name = String::new();
        for character in rest.chars() {
            if character.is_ascii_alphabetic() {
                name.push(character);
                offset += character.len_utf8();
            } else {
                break;
            }
        }
        if name.is_empty() {
            let character = rest.chars().next()?;
            name.push(character);
            offset += character.len_utf8();
        }
        let starred = self
            .source
            .get(offset..)
            .is_some_and(|tail| tail.starts_with('*'));
        Some((name, starred))
    }

    fn take_command(&mut self) -> Option<(String, bool)> {
        let (name, starred) = self.peek_command()?;
        self.position += 1;
        let mut consumed = 0;
        for character in self.source[self.position..].chars() {
            if character.is_ascii_alphabetic() {
                consumed += character.len_utf8();
            } else {
                break;
            }
        }
        if consumed == 0 {
            consumed = self.source[self.position..].chars().next()?.len_utf8();
        }
        self.position += consumed;
        if starred {
            self.position += 1;
        }
        Some((name, starred))
    }

    fn skip_optional_star(&mut self) {
        if self.source[self.position..].starts_with('*') {
            self.position += 1;
        }
    }

    fn skip_optional_argument(&mut self) {
        while self.peek_char().is_some_and(char::is_whitespace) {
            self.position += self.peek_char().map(char::len_utf8).unwrap_or(1);
        }
        if self.peek_char() != Some('[') {
            return;
        }
        self.position += 1;
        let mut depth = 1usize;
        let mut escaped = false;
        while let Some(character) = self.peek_char() {
            self.position += character.len_utf8();
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '[' {
                depth += 1;
            } else if character == ']' {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
        }
    }

    fn skip_space_and_comments(&mut self) {
        loop {
            while self.peek_char().is_some_and(char::is_whitespace) {
                self.position += self.peek_char().map(char::len_utf8).unwrap_or(1);
            }
            if self.peek_char() == Some('%') {
                while let Some(character) = self.peek_char() {
                    self.position += character.len_utf8();
                    if character == '\n' {
                        break;
                    }
                }
            } else {
                break;
            }
        }
    }

    fn skip_whitespace(&mut self) {
        while self.peek_char().is_some_and(char::is_whitespace) {
            self.position += self.peek_char().map(char::len_utf8).unwrap_or(1);
        }
    }

    fn read_group_after_command(&mut self) -> Result<String> {
        while self.peek_char().is_some_and(char::is_whitespace) {
            self.position += self.peek_char().map(char::len_utf8).unwrap_or(1);
        }
        self.read_group()
    }

    fn read_group(&mut self) -> Result<String> {
        if self.peek_char() != Some('{') {
            return Err(Error::Invalid("Expected a braced LaTeX argument".into()));
        }
        self.position += 1;
        let start = self.position;
        let mut depth = 1usize;
        let mut escaped = false;
        while let Some(character) = self.peek_char() {
            self.position += character.len_utf8();
            if escaped {
                escaped = false;
                continue;
            }
            if character == '\\' {
                escaped = true;
            } else if character == '{' {
                depth += 1;
            } else if character == '}' {
                depth -= 1;
                if depth == 0 {
                    return Ok(self.source[start..self.position - 1].to_owned());
                }
            }
        }
        Err(Error::Invalid("Unclosed braced LaTeX argument".into()))
    }

    fn read_environment(&mut self, environment: &str) -> Result<String> {
        let marker = format!("\\end{{{environment}}}");
        let rest = &self.source[self.position..];
        let Some(offset) = rest.find(&marker) else {
            return Err(Error::Invalid(format!(
                "Unclosed LaTeX {environment} environment"
            )));
        };
        let contents = rest[..offset].to_owned();
        self.position += offset + marker.len();
        Ok(contents)
    }

    fn read_paragraph(&mut self) -> String {
        let start = self.position;
        let mut index = self.position;
        let mut depth = 0usize;
        let bytes = self.source.as_bytes();
        while index < bytes.len() {
            if bytes[index] == b'\\' {
                if depth == 0 {
                    if let Some((name, _)) = command_at(self.source, index) {
                        if name == "par" {
                            self.position = command_end(self.source, index);
                            return self.source[start..index].to_owned();
                        }
                        if is_structural_command(&name) {
                            self.position = index;
                            return self.source[start..index].to_owned();
                        }
                    }
                }
                let end = command_end(self.source, index);
                index = if end > index { end } else { index + 1 };
                continue;
            }
            if bytes[index] == b'%' {
                while index < bytes.len() && bytes[index] != b'\n' {
                    index += 1;
                }
                continue;
            }
            match bytes[index] {
                b'{' => depth += 1,
                b'}' => depth = depth.saturating_sub(1),
                b'\n' if depth == 0 => {
                    let tail = &self.source[index..];
                    let blank_len = tail
                        .bytes()
                        .take_while(|byte| *byte == b'\n' || *byte == b' ' || *byte == b'\t')
                        .count();
                    if tail[..blank_len]
                        .bytes()
                        .filter(|byte| *byte == b'\n')
                        .count()
                        >= 2
                    {
                        self.position = index + blank_len;
                        return self.source[start..index].to_owned();
                    }
                }
                _ => {}
            }
            index += self.source[index..]
                .chars()
                .next()
                .map(char::len_utf8)
                .unwrap_or(1);
        }
        self.position = self.source.len();
        self.source[start..].to_owned()
    }

    fn read_inline(&mut self) -> (String, TextStyle) {
        if self.inline_depth >= 64 {
            return (self.source.to_owned(), TextStyle::default());
        }
        let mut output = String::new();
        let mut style = TextStyle::default();
        while self.position < self.source.len() {
            let Some(character) = self.peek_char() else {
                break;
            };
            if character == '%' {
                while let Some(next) = self.peek_char() {
                    self.position += next.len_utf8();
                    if next == '\n' {
                        break;
                    }
                }
                continue;
            }
            if character == '{' {
                if let Ok(group) = self.read_group() {
                    let (text, inner_style) = inline_text_at_depth(&group, self.inline_depth + 1);
                    output.push_str(&text);
                    merge_style(&mut style, inner_style);
                } else {
                    self.position += 1;
                    output.push('{');
                }
                continue;
            }
            if character == '}' {
                self.position += 1;
                continue;
            }
            if character == '~' {
                self.position += 1;
                output.push(' ');
                continue;
            }
            if character != '\\' {
                self.position += character.len_utf8();
                output.push(character);
                continue;
            }
            let Some((name, _)) = self.take_command() else {
                output.push('\\');
                self.position += 1;
                continue;
            };
            if matches!(name.as_str(), "\\" | "newline") {
                output.push('\n');
                continue;
            }
            if name == "par" {
                output.push('\n');
                continue;
            }
            let style_flag = match name.as_str() {
                "textbf" => Some(0),
                "textit" | "emph" => Some(1),
                "underline" => Some(2),
                "sout" | "st" => Some(3),
                _ => None,
            };
            if let Some(flag) = style_flag {
                if let Ok(group) = self.read_group_after_command() {
                    let (text, inner_style) = inline_text_at_depth(&group, self.inline_depth + 1);
                    output.push_str(&text);
                    merge_style(&mut style, inner_style);
                    match flag {
                        0 => style.bold = true,
                        1 => style.italic = true,
                        2 => style.underline = true,
                        3 => style.strikethrough = true,
                        _ => {}
                    }
                }
                continue;
            }
            let escaped = match name.as_str() {
                "{" => Some('{'),
                "}" => Some('}'),
                "$" => Some('$'),
                "&" => Some('&'),
                "#" => Some('#'),
                "%" => Some('%'),
                "_" => Some('_'),
                "textbackslash" => Some('\\'),
                "textasciitilde" => Some('~'),
                "textasciicircum" => Some('^'),
                "textendash" => Some('–'),
                "textemdash" => Some('—'),
                "ldots" => Some('…'),
                "LaTeX" => {
                    output.push_str("LaTeX");
                    None
                }
                "TeX" => {
                    output.push_str("TeX");
                    None
                }
                _ => None,
            };
            if let Some(character) = escaped {
                output.push(character);
                if matches!(
                    name.as_str(),
                    "textbackslash" | "textasciitilde" | "textasciicircum"
                ) && self.peek_char() == Some('{')
                    && let Ok(group) = self.read_group()
                    && !group.is_empty()
                {
                    output.push_str(&inline_text_at_depth(&group, self.inline_depth + 1).0);
                }
                continue;
            }
            if name == "bfseries" {
                style.bold = true;
                continue;
            }
            if name == "itshape" {
                style.italic = true;
                continue;
            }
            if matches!(name.as_str(), "input" | "include" | "includegraphics") {
                let _ = self.read_group_after_command();
                continue;
            }
            if matches!(name.as_str(), "hspace" | "vspace" | "hspace*" | "vspace*") {
                let _ = self.read_group_after_command();
                output.push(' ');
            } else if matches!(
                name.as_str(),
                "centering"
                    | "raggedright"
                    | "raggedleft"
                    | "noindent"
                    | "small"
                    | "large"
                    | "Large"
                    | "Huge"
            ) {
                // Layout-only declarations are not part of paragraph text.
            } else if self.peek_char().is_some_and(char::is_whitespace) {
                output.push(' ');
            }
        }
        (output.trim().to_owned(), style)
    }
}

fn command_at(source: &str, index: usize) -> Option<(String, bool)> {
    let parser = Parser {
        source,
        position: index,
        inline_depth: 0,
    };
    parser.peek_command()
}

fn command_end(source: &str, index: usize) -> usize {
    let mut parser = Parser {
        source,
        position: index,
        inline_depth: 0,
    };
    parser.take_command();
    parser.position
}

fn is_structural_command(name: &str) -> bool {
    name.starts_with("SC")
        || matches!(
            name,
            "newpage"
                | "clearpage"
                | "pagebreak"
                | "chapter"
                | "part"
                | "section"
                | "subsection"
                | "paragraph"
                | "begin"
                | "end"
        )
}

fn merge_style(target: &mut TextStyle, source: TextStyle) {
    target.bold |= source.bold;
    target.italic |= source.italic;
    target.underline |= source.underline;
    target.strikethrough |= source.strikethrough;
}
