//! Rich clipboard fragments share the editor's Fountain emphasis representation.
use crate::{fountain, xml_escape};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use scrupulous_studio_doc::{Document, TextStyle};

mod detect;
mod rtf;
pub use detect::{DetectedPaste, PasteSource, detect};
pub use rtf::read as read_rtf;

/// Represent literal clipboard characters without interpreting them as emphasis.
pub fn literal_text(text: &str) -> String {
    let mut styled = StyledText::default();
    styled.push(text, TextStyle::default());
    styled.inline()
}

#[derive(Clone, Debug)]
pub struct ClipboardText {
    pub text: String,
    pub html: String,
    pub rtf: String,
}

/// Normalize pasted prose while retaining paragraph and soft line breaks.
pub fn clean_text(text: &str) -> String {
    StyledText {
        runs: vec![(text.to_owned(), TextStyle::default())],
    }
    .clean()
    .runs
    .into_iter()
    .map(|(text, _)| text)
    .collect::<String>()
    .trim()
    .to_owned()
}

/// Normalize visible whitespace across emphasis boundaries and retain the styles.
pub fn clean_formatted_text(text: &str) -> String {
    StyledText {
        runs: fountain::styled_runs(text, TextStyle::default()),
    }
    .clean()
    .inline()
}

pub struct TextInsertion {
    pub text: String,
    pub cursor: usize,
    /// Whitespace and closing emphasis markers removed from the original suffix.
    pub suffix_trimmed: usize,
}

pub struct PasteSuffix {
    pub text: String,
    pub removed: usize,
    pub leading_markers: usize,
}

/// Balance a suffix moved to another paragraph, retaining its source-offset mapping.
pub fn prepare_suffix(text: &str, start: usize) -> Option<PasteSuffix> {
    let length = text.chars().count();
    if start > length {
        return None;
    }
    let (_, _, removed) = fountain::insertion_context(text, start, start);
    let suffix = fountain::selected_text(text, start + removed, length);
    let leading_markers = suffix
        .chars()
        .count()
        .saturating_sub(length - start - removed);
    Some(PasteSuffix {
        text: suffix,
        removed,
        leading_markers,
    })
}

/// Insert a clipboard fragment at Unicode scalar offsets, with prose boundaries.
pub fn insert_text(
    text: &str,
    start: usize,
    end: usize,
    pasted: &str,
    capitalize: bool,
) -> Option<TextInsertion> {
    if start > end {
        return None;
    }
    let byte = |offset| {
        text.char_indices()
            .map(|(byte, _)| byte)
            .chain(std::iter::once(text.len()))
            .nth(offset)
    };
    let (a, original_end) = (byte(start)?, byte(end)?);
    let mut pasted = clean_formatted_text(pasted);
    if pasted.is_empty() {
        return Some(TextInsertion {
            text: text.to_owned(),
            cursor: start,
            suffix_trimmed: 0,
        });
    }
    let horizontal_space = |ch: char| ch.is_whitespace() && !matches!(ch, '\n' | '\r');
    let prefix = text[..a].trim_end_matches(horizontal_space);
    let (before_style, after_style, suffix_trimmed) = fountain::insertion_context(text, start, end);
    let b = byte(end + suffix_trimmed)?;
    let suffix = &text[b..];
    let prefix_end = prefix.chars().count();
    let visible_prefix = fountain::selected_plain_text(text, 0, prefix_end);
    let visible_suffix =
        fountain::selected_plain_text(text, end + suffix_trimmed, text.chars().count());
    if capitalize {
        let mut context = visible_prefix.clone();
        let mut capitalized = StyledText::default();
        let mut source_started = false;
        for (text, style) in fountain::styled_runs(&pasted, TextStyle::default()) {
            for ch in text.chars() {
                let word_start = !source_started
                    || context.chars().next_back().is_some_and(|ch| {
                        ch.is_whitespace()
                            || matches!(ch, '"' | '“' | '”' | '‘' | '’' | '(' | '[' | '{')
                    });
                let value = if ch.is_alphabetic() && word_start && sentence_start(&context) {
                    ch.to_uppercase().to_string()
                } else {
                    ch.to_string()
                };
                source_started |= ch.is_alphanumeric();
                context.push_str(&value);
                capitalized.push(&value, style);
            }
        }
        pasted = capitalized.inline();
    }
    let visible_paste = fountain::plain_text(&pasted);
    let selected = fountain::selected_plain_text(text, start, end);
    let word_char = |ch: char| ch.is_alphanumeric() || matches!(ch, '\'' | '’' | '-');
    let fragment = visible_paste.chars().all(word_char) && selected.chars().all(word_char);
    let left_attached =
        prefix.len() == a && visible_prefix.chars().next_back().is_some_and(word_char);
    let right_attached = suffix.len() == text.len() - original_end
        && visible_suffix.chars().next().is_some_and(word_char);
    let partial_left = fragment && left_attached && (start < end || right_attached);
    let partial_right = fragment && right_attached && (start < end || left_attached);
    let left_space = !partial_left && boundary_space(&visible_prefix, &visible_paste);
    let right_space = !partial_right
        && boundary_space(&format!("{visible_prefix}{visible_paste}"), &visible_suffix);
    let (pasted, closing_style, opening_style) =
        fountain::join_styles(&pasted, before_style, after_style);
    let text = format!(
        "{prefix}{}{pasted}{closing_style}{}{opening_style}{suffix}",
        if left_space { " " } else { "" },
        if right_space { " " } else { "" }
    );
    let cursor = prefix.chars().count()
        + usize::from(left_space)
        + pasted.chars().count()
        + closing_style.chars().count()
        + usize::from(right_space)
        + opening_style.chars().count();
    Some(TextInsertion {
        text,
        cursor,
        suffix_trimmed,
    })
}

fn sentence_start(prefix: &str) -> bool {
    let prefix = crate::markdown::list_item(prefix.trim_start()).unwrap_or(prefix);
    if prefix.trim().is_empty() || prefix.ends_with(['\n', '\r']) {
        return true;
    }
    let context = prefix.trim_end_matches(|ch: char| {
        ch.is_whitespace()
            || matches!(
                ch,
                '(' | ')' | '[' | ']' | '{' | '}' | '"' | '“' | '”' | '‘' | '’'
            )
    });
    if context.is_empty() {
        return true;
    }
    if !context.ends_with(['.', '!', '?']) {
        return false;
    }
    let word = context
        .split_whitespace()
        .next_back()
        .unwrap_or("")
        .to_lowercase();
    !matches!(
        word.as_str(),
        "mr."
            | "mrs."
            | "ms."
            | "dr."
            | "prof."
            | "sr."
            | "jr."
            | "st."
            | "vs."
            | "e.g."
            | "i.e."
            | "a.m."
            | "p.m."
            | "no."
            | "fig."
            | "vol."
    )
}

fn boundary_space(left: &str, right: &str) -> bool {
    let (Some(a), Some(b)) = (left.chars().next_back(), right.chars().next()) else {
        return false;
    };
    if a.is_whitespace()
        || b.is_whitespace()
        || matches!(a, '(' | '[' | '{' | '“' | '‘' | '$' | '#' | '@')
        || matches!(
            b,
            ',' | '.' | ';' | ':' | '!' | '?' | '%' | ')' | ']' | '}' | '”' | '’'
        )
        || matches!(a, '\'' | '-' | '–' | '—' | '/')
        || matches!(b, '\'' | '-' | '–' | '—' | '/')
    {
        return false;
    }
    if a == '"'
        && left[..left.len() - 1]
            .chars()
            .next_back()
            .is_none_or(|ch| ch.is_whitespace() || matches!(ch, '(' | '[' | '{'))
    {
        return false;
    }
    if b == '"'
        && right[1..]
            .chars()
            .next()
            .is_none_or(|ch| ch.is_whitespace() || ch.is_ascii_punctuation())
    {
        return false;
    }
    if a == '.'
        && b.is_numeric()
        && left[..left.len() - 1]
            .chars()
            .next_back()
            .is_some_and(char::is_numeric)
    {
        return false;
    }
    true
}

pub fn write(document: &Document) -> ClipboardText {
    let mut document = document.clone();
    for paragraph in &mut document.paragraphs {
        paragraph.text = clean_formatted_text(&paragraph.text);
    }
    let document = &document;
    let source = fountain::write_fragment(document);
    let mut html = format!(
        "<div data-scriptcraft-fountain=\"{}\">",
        STANDARD.encode(source.as_bytes())
    );
    let mut rtf = String::from("{\\rtf1\\ansi\\ansicpg1252\\uc1 ");
    let mut text = String::new();
    for (index, paragraph) in document.paragraphs.iter().enumerate() {
        if index > 0 {
            text.push_str("\n\n");
            rtf.push_str("\\par ");
        }
        html.push_str("<p>");
        for (value, style) in
            fountain::styled_runs(&paragraph.text, document.paragraph_style(paragraph))
        {
            text.push_str(&value);
            let mut content = xml_escape(&value).replace('\n', "<br>");
            for (enabled, tag) in [
                (style.bold, "b"),
                (style.italic, "i"),
                (style.underline, "u"),
                (style.strikethrough, "s"),
            ] {
                if enabled {
                    content = format!("<{tag}>{content}</{tag}>");
                }
            }
            html.push_str(&content);
            rtf.push('{');
            for (enabled, control) in [
                (style.bold, "\\b "),
                (style.italic, "\\i "),
                (style.underline, "\\ul "),
                (style.strikethrough, "\\strike "),
            ] {
                if enabled {
                    rtf.push_str(control);
                }
            }
            for ch in value.chars() {
                match ch {
                    '\\' | '{' | '}' => {
                        rtf.push('\\');
                        rtf.push(ch);
                    }
                    '\n' => rtf.push_str("\\line "),
                    '\t' => rtf.push_str("\\tab "),
                    ch if ch.is_ascii() => rtf.push(ch),
                    ch => {
                        for unit in ch.encode_utf16(&mut [0; 2]) {
                            rtf.push_str(&format!("\\u{}?", *unit as i16));
                        }
                    }
                }
            }
            rtf.push('}');
        }
        html.push_str("</p>");
    }
    html.push_str("</div>");
    rtf.push('}');
    ClipboardText {
        text: clean_text(&text),
        html,
        rtf,
    }
}

pub fn write_inline(document: &Document) -> ClipboardText {
    let mut inline = document.clone();
    for (original, paragraph) in document.paragraphs.iter().zip(&mut inline.paragraphs) {
        paragraph.style = document.paragraph_style(original);
        paragraph.style_override = true;
        paragraph.kind = scrupulous_studio_doc::Element::Action;
        paragraph.scene_number = None;
        paragraph.dual = false;
    }
    write(&inline)
}

/// Convert HTML from another application, or recover our own screenplay fragment.
pub fn read_html(html: &str) -> Option<String> {
    if html.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
        return None;
    }
    crate::html::read_clipboard(html)
}

pub(crate) fn decode_fragment(value: &str) -> Option<String> {
    let bytes = STANDARD.decode(value).ok()?;
    let source = String::from_utf8(bytes).ok()?;
    fountain::read(&source).ok()?;
    Some(source)
}

#[derive(Default)]
pub(crate) struct StyledText {
    runs: Vec<(String, TextStyle)>,
}

impl StyledText {
    fn clean(self) -> Self {
        let mut cleaned = Self::default();
        let mut pending_space = false;
        let mut space_style = TextStyle::default();
        let mut line_start = true;
        let mut previous_cr = false;
        for (text, style) in self.runs {
            for ch in text.chars() {
                if ch == '\n' && previous_cr {
                    previous_cr = false;
                    continue;
                }
                previous_cr = ch == '\r';
                if matches!(ch, '\r' | '\n') {
                    cleaned.push("\n", TextStyle::default());
                    pending_space = false;
                    line_start = true;
                } else if ch.is_whitespace() {
                    if !pending_space {
                        space_style = style;
                    }
                    pending_space = !line_start;
                } else {
                    if pending_space {
                        cleaned.push(" ", space_style);
                    }
                    cleaned.push(ch.encode_utf8(&mut [0; 4]), style);
                    pending_space = false;
                    line_start = false;
                }
            }
        }
        cleaned
    }
    pub(crate) fn push(&mut self, text: &str, style: TextStyle) {
        if text.is_empty() {
            return;
        }
        if let Some((value, previous)) = self.runs.last_mut()
            && *previous == style
        {
            value.push_str(text);
        } else {
            self.runs.push((text.to_owned(), style));
        }
    }

    pub(crate) fn paragraph_break(&mut self) {
        if self
            .runs
            .last()
            .is_some_and(|(text, _)| !text.ends_with("\n\n"))
        {
            self.push("\n\n", TextStyle::default());
        }
    }

    fn inline(self) -> String {
        let mut source = String::new();
        for (text, style) in self.runs {
            for line in text.split_inclusive('\n') {
                let content = line.trim();
                let leading = &line[..line.len() - line.trim_start().len()];
                source.push_str(leading);
                if content.is_empty() {
                    continue;
                }
                let marker = format!(
                    "{}{}{}{}{}",
                    if style.underline { "_" } else { "" },
                    if style.bold { "**" } else { "" },
                    if style.italic { "*" } else { "" },
                    if style.strikethrough { "~~" } else { "" },
                    if style.highlight { "+" } else { "" },
                );
                source.push_str(&marker);
                for ch in content.chars() {
                    if matches!(ch, '\\' | '*' | '_' | '~' | '+') {
                        source.push('\\');
                    }
                    source.push(ch);
                }
                source.extend(marker.chars().rev());
                source.push_str(&line[line.trim_end().len()..]);
            }
        }
        source.trim().to_owned()
    }

    pub(crate) fn fountain(self) -> Option<String> {
        let source = self.clean().inline();
        if source.is_empty() {
            return None;
        }
        Some(
            source
                .split("\n\n")
                .map(|paragraph| format!("!{paragraph}"))
                .collect::<Vec<_>>()
                .join("\n\n"),
        )
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn characters(source: &str) -> Vec<(char, TextStyle)> {
        let document = fountain::read(source).unwrap();
        document
            .paragraphs
            .iter()
            .flat_map(|paragraph| {
                fountain::styled_runs(&paragraph.text, document.paragraph_style(paragraph))
                    .into_iter()
                    .flat_map(|(text, style)| {
                        text.chars()
                            .filter(|ch| !ch.is_whitespace())
                            .map(|ch| (ch, style))
                            .collect::<Vec<_>>()
                    })
            })
            .collect()
    }

    #[test]
    fn smart_formatting_joins_nested_and_crossing_emphasis_without_literal_markers() {
        for (marked, pasted, expected) in [
            ("**left |right**", "**new**", "**left new right**"),
            ("*left |right*", "**new**", "*left **new** right*"),
            ("_left |right_", "_new_", "_left new right_"),
            ("~~left |right~~", "~~new~~", "~~left new right~~"),
            ("**word|**", "**new**", "**word new**"),
        ] {
            let at = marked[..marked.find('|').unwrap()].chars().count();
            let original = marked.replace('|', "");
            let insertion = insert_text(&original, at, at, pasted, false).unwrap();
            assert_eq!(
                fountain::plain_text(&insertion.text),
                fountain::plain_text(expected),
                "{}",
                insertion.text
            );
            assert_eq!(
                characters(&format!("!{}", insertion.text)),
                characters(&format!("!{expected}")),
                "{}",
                insertion.text
            );
        }
        for (original, start, end, pasted, expected) in [
            ("**word**", 2, 6, "new", "**new**"),
            (
                "**left middle** plain end",
                7,
                21,
                "**new**",
                "**left new** end",
            ),
            (
                "left plain **middle end**",
                5,
                19,
                "**new**",
                "left **new end**",
            ),
        ] {
            let insertion = insert_text(original, start, end, pasted, false).unwrap();
            assert_eq!(
                fountain::plain_text(&insertion.text),
                fountain::plain_text(expected),
                "{}",
                insertion.text
            );
            assert_eq!(
                characters(&format!("!{}", insertion.text)),
                characters(&format!("!{expected}")),
                "{}",
                insertion.text
            );
        }
    }

    #[test]
    fn smart_formatting_preserves_html_lists_tables_and_heading_emphasis() {
        let html = "<h2>Notes</h2><ol start=\"3\"><li><b>First</b></li><li value=\"7\"><i>Second</i></li></ol><ul><li>Third<ul><li><u>Nested</u></li></ul></li></ul>";
        for plain in [
            "Notes\n3. First\n7. Second\n• Third\n◦ Nested",
            "Notes\nFirst\nSecond\nThird\nNested",
        ] {
            let detected = detect(plain, Some(html), None);
            assert_eq!(detected.source, PasteSource::Web);
            let document = fountain::read(&detected.fountain.unwrap()).unwrap();
            assert_eq!(
                document
                    .paragraphs
                    .iter()
                    .map(|p| fountain::plain_text(&p.text))
                    .collect::<Vec<_>>(),
                vec!["Notes", "3. First", "7. Second", "• Third", "◦ Nested"]
            );
            assert!(document.paragraphs[0].text.contains("**Notes**"));
            assert!(document.paragraphs[1].text.contains("**First**"));
            assert!(document.paragraphs[2].text.contains("*Second*"));
            assert!(document.paragraphs[4].text.contains("_Nested_"));
        }
        let detected = detect(
            "Name\tScore\nMira\t3",
            Some(
                "<table><tr><th>Name</th><th>Score</th></tr><tr><td>Mira</td><td>3</td></tr></table>",
            ),
            None,
        );
        assert_eq!(detected.source, PasteSource::Web);
        let document = fountain::read(&detected.fountain.unwrap()).unwrap();
        assert_eq!(
            fountain::plain_text(&document.paragraphs[0].text),
            "Name Score"
        );
        assert_eq!(document.paragraphs[1].text, "Mira 3");
        assert_eq!(
            fountain::plain_text(&clean_formatted_text(r"C:\Users\Jane\file_name.txt")),
            r"C:\Users\Jane\file_name.txt"
        );
    }

    #[test]
    fn smart_clipboard_normalizes_whitespace_without_losing_styles_or_lines() {
        assert_eq!(
            clean_text(" \talpha  \u{00a0} beta \r\n  gamma  \n\n delta  "),
            "alpha beta\ngamma\n\ndelta"
        );
        let cleaned = clean_formatted_text("  **quiet   _blue_  room** \n\n *another   line*  ");
        assert_eq!(
            fountain::plain_text(&cleaned),
            "quiet blue room\n\nanother line"
        );
        assert!(!cleaned.contains("  "));
        assert_eq!(
            characters(&format!("!{cleaned}")),
            characters("!**quiet _blue_ room**\n\n!*another line*")
        );
        assert_eq!(clean_formatted_text(&cleaned), cleaned);
    }

    #[test]
    fn smart_clipboard_insertion_handles_words_punctuation_casing_and_unicode() {
        for (marked, pasted, expected) in [
            ("The |fox.", "  quick  brown  ", "The quick brown fox."),
            ("The| fox.", "quick", "The quick fox."),
            ("The  |fox.", "quick", "The quick fox."),
            ("Hello| world.", ",", "Hello, world."),
            ("Hello|, world.", " there ", "Hello there, world."),
            ("He said, \"|\".", "hello", "He said, \"hello\"."),
            ("He stopped. (“|”)", "hello", "He stopped. (“Hello”)"),
            (
                "Before. |After.",
                "  élise   smiled.  she waved. ",
                "Before. Élise smiled. She waved. After.",
            ),
            ("Dr. |arrived.", "Mira", "Dr. Mira arrived."),
            ("|", "example.com is here", "Example.com is here"),
            ("The |fox.", "**quick**", "The **quick** fox."),
            ("We met |today.", "Élise", "We met Élise today."),
            ("We met |today.", "NASA", "We met NASA today."),
            ("rain|coat", "bow", "rainbowcoat"),
            ("3.|", "14", "3.14"),
            ("|", "ßeta", "SSeta"),
        ] {
            let at = marked[..marked.find('|').unwrap()].chars().count();
            let original = marked.replace('|', "");
            let insertion = insert_text(&original, at, at, pasted, true).unwrap();
            assert_eq!(insertion.text, expected, "{marked} + {pasted:?}");
            assert!(insertion.cursor <= insertion.text.chars().count());
        }
        assert_eq!(
            insert_text("The cat.", 4, 7, " dog ", true).unwrap().text,
            "The dog."
        );
        assert_eq!(
            insert_text("walking", 4, 7, "ed", true).unwrap().text,
            "walked"
        );
        assert_eq!(insert_text("", 0, 0, "hello", false).unwrap().text, "hello");
        assert!(insert_text("é", 2, 2, "hello", true).is_none());
    }

    #[test]
    fn rich_clipboard_round_trips_mixed_styles_unicode_and_literal_markers() {
        let source = r"!A **Café _noir_** *ici* ~~gone~~ \*literal\* 😀";
        let document = fountain::read(source).unwrap();
        let output = write(&document);
        assert_eq!(output.text, "A Café noir ici gone *literal* 😀");
        assert!(output.html.contains("<u>"));
        assert!(output.rtf.contains("\\strike "));
        assert_eq!(
            characters(&read_html(&output.html).unwrap()),
            characters(source)
        );
        assert_eq!(
            characters(&read_rtf(output.rtf.as_bytes()).unwrap()),
            characters(source)
        );
    }

    #[test]
    fn rich_clipboard_html_retains_nested_styles_and_css_without_leaking() {
        let html = r#"<html><head><style>.mark {text-decoration:underline line-through}</style></head><body><p>A <b>bold <i>and italic</i> bold</b> normal <span class="mark">both</span>.</p><p>Next <b><span style="font-weight:normal">plain</span></b>.</p></body></html>"#;
        let expected = "!A **bold** ***and italic*** **bold** normal _~~both~~_.\n\n!Next plain.";
        let source = read_html(html).unwrap();
        assert_eq!(characters(&source), characters(expected), "{source}");
        assert_eq!(fountain::read(&source).unwrap().paragraphs.len(), 2);
    }

    #[test]
    fn rich_clipboard_rtf_restores_groups_and_decodes_unicode() {
        let rtf = br"{\rtf1\ansi{\fonttbl{\f0 Courier;}}A {\b bold {\i both} bold} plain {\ul under}{\strike gone} Caf\'e9 \u-10179?\u-8704?\par Next.}";
        let source = read_rtf(rtf).unwrap();
        let expected = "!A **bold** ***both*** **bold** plain _under_~~gone~~ Café 😀\n\n!Next.";
        assert_eq!(characters(&source), characters(expected), "{source}");
        assert_eq!(fountain::read(&source).unwrap().paragraphs.len(), 2);
        assert!(read_rtf(br"{\rtf1 broken").is_none());
    }
}
