//! Fade In Pro (`.fadein`) and Open Screenplay Format (`.xml`) screenplay adapter.
mod revisions;
mod styles;

use crate::{Error, Result, decode_text, xml_escape, zip};
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use scrupulous_studio_doc::{
    Color, Document, Element, Id, MAX_FILE_BYTES, Note, NumberScheme, Paper, Paragraph,
    SmartCategory, TextStyle, TextStyleRange, TitleAlignment, TitleField, TitleFormat, TitlePage,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use styles::Geometry;

fn invalid(e: impl std::fmt::Display) -> Error {
    Error::Invalid(format!("Invalid Fade In document: {e}"))
}

#[derive(Clone, Debug)]
struct Node {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<Child>,
}

#[derive(Clone, Debug)]
enum Child {
    Element(Node),
    Text(String),
}

impl Node {
    fn new(name: &str) -> Self {
        Self {
            name: name.into(),
            attrs: Vec::new(),
            children: Vec::new(),
        }
    }

    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn elements(&self) -> impl Iterator<Item = &Node> {
        self.children.iter().filter_map(|c| match c {
            Child::Element(n) => Some(n),
            Child::Text(_) => None,
        })
    }

    fn child(&self, name: &str) -> Option<&Node> {
        self.elements().find(|n| n.name.eq_ignore_ascii_case(name))
    }

    fn text(&self) -> String {
        self.children
            .iter()
            .filter_map(|c| match c {
                Child::Text(s) => Some(s.as_str()),
                Child::Element(_) => None,
            })
            .collect()
    }
}

fn attr<'a>(node: Option<&'a Node>, name: &str) -> Option<&'a str> {
    node.and_then(|node| node.attr(name))
}

fn flag(node: Option<&Node>, name: &str) -> Option<bool> {
    match attr(node, name)?.to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" => Some(true),
        "0" | "false" | "no" => Some(false),
        _ => None,
    }
}

fn number(node: Option<&Node>, name: &str) -> Option<f32> {
    attr(node, name)?
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
}

fn base_style(node: Option<&Node>) -> Option<&str> {
    attr(node, "basestyle").or_else(|| attr(node, "basestylename"))
}

fn put_attr(out: &mut String, key: &str, value: &str) {
    let escaped = xml_escape(value);
    let _ = write!(
        out,
        " {key}=\"{}\"",
        escaped
            .replace('\t', "&#9;")
            .replace('\n', "&#10;")
            .replace('\r', "&#13;")
    );
}

fn put_num(out: &mut String, key: &str, value: f32) {
    let _ = write!(out, " {key}=\"{value:.3}\"");
}

fn write_emphasis(out: &mut String, style: TextStyle, explicit: bool) {
    for (key, enabled) in [
        ("bold", style.bold),
        ("italic", style.italic),
        ("underline", style.underline),
        ("strikethrough", style.strikethrough),
    ] {
        if enabled || explicit {
            put_attr(out, key, if enabled { "1" } else { "0" });
        }
    }
}

fn start_node(e: &BytesStart<'_>) -> Result<Node> {
    let mut n = Node::new(e.name().as_ref());
    for a in e.attributes() {
        let a = a.map_err(invalid)?;
        n.attrs.push((
            a.key.as_ref().into(),
            a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map_err(invalid)?
                .into_owned(),
        ));
    }
    Ok(n)
}

fn append_node(stack: &mut [Node], root: &mut Option<Node>, n: Node) -> Result<()> {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(Child::Element(n));
    } else if root.replace(n).is_some() {
        return Err(invalid("multiple root elements"));
    }
    Ok(())
}

fn valid_xml_character(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\r' | '\u{20}'..='\u{d7ff}' | '\u{e000}'..='\u{fffd}' | '\u{10000}'..='\u{10ffff}')
}

fn parse_xml(text: &str) -> Result<Node> {
    if text.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
        return Err(invalid("file exceeds 16 MiB"));
    }
    if !text.chars().all(valid_xml_character) {
        return Err(invalid(
            "input contains a character XML 1.0 cannot represent",
        ));
    }
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let mut reader = Reader::from_str(text);
    reader.config_mut().check_comments = true;
    let mut stack: Vec<Node> = Vec::new();
    let mut root = None;
    let mut count = 0;
    loop {
        let event = reader.read_event().map_err(invalid)?;
        match event {
            Event::Start(e) => {
                count += 1;
                if stack.len() >= 64 || count > 500_000 {
                    return Err(invalid("XML structure limit exceeded"));
                }
                stack.push(start_node(&e)?);
            }
            Event::Empty(e) => {
                count += 1;
                if stack.len() >= 64 || count > 500_000 {
                    return Err(invalid("XML structure limit exceeded"));
                }
                append_node(&mut stack, &mut root, start_node(&e)?)?;
            }
            Event::End(e) => {
                let n = stack
                    .pop()
                    .ok_or_else(|| invalid("unexpected closing tag"))?;
                if n.name != e.name().as_ref() {
                    return Err(invalid("mismatched closing tag"));
                }
                append_node(&mut stack, &mut root, n)?;
            }
            Event::Text(t) => {
                let s = t
                    .xml_content(quick_xml::XmlVersion::Implicit1_0)
                    .into_owned();
                if let Some(n) = stack.last_mut() {
                    n.children.push(Child::Text(s));
                } else if !s.trim().is_empty() {
                    return Err(invalid("text outside root"));
                }
            }
            Event::CData(t) => {
                let s = t
                    .xml_content(quick_xml::XmlVersion::Implicit1_0)
                    .into_owned();
                stack
                    .last_mut()
                    .ok_or_else(|| invalid("CDATA outside root"))?
                    .children
                    .push(Child::Text(s));
            }
            Event::GeneralRef(e) => {
                let name = e.as_ref();
                let s = if let Some(c) = e.resolve_char_ref().map_err(invalid)? {
                    if !valid_xml_character(c) {
                        return Err(invalid("invalid XML character reference"));
                    }
                    c.to_string()
                } else {
                    quick_xml::escape::resolve_predefined_entity(&name)
                        .ok_or_else(|| invalid("unknown entity"))?
                        .into()
                };
                stack
                    .last_mut()
                    .ok_or_else(|| invalid("entity outside root"))?
                    .children
                    .push(Child::Text(s));
            }
            Event::Comment(_) | Event::PI(_) | Event::Decl(_) => {}
            Event::DocType(_) => return Err(invalid("DTD and external entities are not allowed")),
            Event::Eof => break,
        }
    }
    if !stack.is_empty() {
        return Err(invalid("incomplete document"));
    }
    let root = root.ok_or_else(|| invalid("missing root"))?;
    if !root.name.eq_ignore_ascii_case("document") || root.child("paragraphs").is_none() {
        return Err(invalid(
            "expected an Open Screenplay Format document with paragraphs",
        ));
    }
    Ok(root)
}

fn inline_text(node: &Node, out: &mut String, style: &mut TextStyle) {
    for child in &node.children {
        match child {
            Child::Text(text) => out.push_str(text),
            Child::Element(child) => {
                match child.name.as_str() {
                    "b" => style.bold = true,
                    "i" => style.italic = true,
                    "u" => style.underline = true,
                    "s" | "strike" => style.strikethrough = true,
                    "br" => out.push('\n'),
                    _ => {}
                }
                inline_text(child, out, style);
            }
        }
    }
}

fn extract_text_run(run: &Node, inherited: TextStyle) -> (String, TextStyle) {
    let mut text = String::new();
    let mut style = styles::emphasis(Some(run), inherited);
    inline_text(run, &mut text, &mut style);
    (text, style)
}

fn extract_paragraph(
    para: &Node,
    inherited: TextStyle,
    legacy: bool,
    mut on_run: impl FnMut(Option<i32>, &str),
) -> (String, TextStyle, Vec<TextStyleRange>) {
    let mut text = String::new();
    let mut style = TextStyle::default();
    let mut found_run = false;
    let mut offset = 0;
    let mut ranges = Vec::new();
    for run in para.elements().filter(|n| n.name == "text") {
        found_run = true;
        let (content, mut emphasis) = extract_text_run(run, inherited);
        let revision = revisions::run_index(run);
        let start = text.len();
        if legacy && content.contains('<') {
            legacy_text(&content, &mut text, &mut emphasis, revision, &mut on_run);
        } else {
            on_run(revision, &content);
            text.push_str(&content);
        }
        let end = offset + text[start..].chars().count();
        TextStyleRange::push(&mut ranges, offset, end, emphasis);
        offset = end;
        style = scrupulous_studio_doc::emphasis::combine(style, emphasis);
    }
    if found_run {
        ranges.retain(|range| range.style != style);
        (text, style, ranges)
    } else {
        (para.text(), inherited, ranges)
    }
}

fn legacy_text(
    mut input: &str,
    output: &mut String,
    style: &mut TextStyle,
    default_revision: Option<i32>,
    on_run: &mut impl FnMut(Option<i32>, &str),
) {
    let mut revision = default_revision;
    while let Some(open) = input.find('<') {
        let Some(close) = input[open..].find('>').map(|i| open + i) else {
            break;
        };
        let tag = &input[open + 1..close];
        let (name, value) = tag.split_once('=').unwrap_or((tag, ""));
        let recognized = match name {
            "b" => {
                style.bold = true;
                true
            }
            "i" => {
                style.italic = true;
                true
            }
            "u" => {
                style.underline = true;
                true
            }
            "s" => {
                style.strikethrough = true;
                true
            }
            "/b" | "/i" | "/u" | "/s" => true,
            "font" | "size" | "color" | "bgcolor" | "link" => !value.is_empty(),
            "/font" | "/size" | "/color" | "/bgcolor" | "/link" => true,
            "rev" => !value.is_empty(),
            "/rev" => true,
            _ => false,
        };
        let end = if recognized { open } else { close + 1 };
        let text = &input[..end];
        on_run(revision, text);
        output.push_str(text);
        if name == "rev" {
            revision = value.trim_matches('"').parse().ok().or(default_revision);
        } else if name == "/rev" {
            revision = default_revision;
        }
        input = &input[close + 1..];
    }
    on_run(revision, input);
    output.push_str(input);
}

fn parse_hex_color(hex: &str) -> Option<Color> {
    let hex = hex.trim().trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let rgb = u32::from_str_radix(hex, 16).ok()?;
    Some(Color((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8))
}

fn color_hex(Color(r, g, b): Color) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn read_settings(root: &Node, d: &mut Document) {
    if let Some(settings) = root.child("settings") {
        if let (Some(width), Some(height)) = (
            settings
                .attr("page_width")
                .and_then(|value| value.parse::<f32>().ok()),
            settings
                .attr("page_height")
                .and_then(|value| value.parse::<f32>().ok()),
        ) {
            let (width, height) = if width > 100.0 || height > 100.0 {
                // OSF page dimensions use tenths of a millimeter (254 units per inch).
                (width * 72.0 / 254.0, height * 72.0 / 254.0)
            } else {
                (width * 72.0, height * 72.0)
            };
            if let Some(paper) = Paper::from_points(width, height) {
                d.paper = paper;
            }
        }

        if let Some(v) = settings.attr("dialogue_continues") {
            let b = matches!(v, "true" | "1" | "yes");
            d.more_continues.dialogue_continued = b;
            d.more_continues.automatic_character_continued = b;
        }
        if let Some(v) = settings.attr("dialogue_pagebreaks") {
            d.more_continues.dialogue_more = matches!(v, "true" | "1" | "yes");
        }
        if let Some(v) = settings.attr("cont_text") {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                d.more_continues.dialogue_continued_text =
                    if trimmed.eq_ignore_ascii_case("(cont'd)") {
                        "(CONT'D)".into()
                    } else {
                        v.into()
                    };
            }
        }
        if let Some(v) = settings.attr("more_text") {
            if !v.is_empty() {
                d.more_continues.dialogue_more_text = v.into();
            }
        }
        if let Some(v) = settings.attr("scenes_continue") {
            let b = matches!(v, "true" | "1" | "yes");
            d.more_continues.scene_bottom = b;
            d.more_continues.scene_top = b;
        }
        if let Some(v) = settings.attr("continued_text") {
            if !v.is_empty() {
                d.more_continues.scene_top_text = if v.ends_with(':') {
                    v.into()
                } else {
                    format!("{v}:")
                };
                d.more_continues.scene_bottom_text = if v.starts_with('(') {
                    v.into()
                } else {
                    format!("({v})")
                };
            }
        }
        if let Some(v) = settings.attr("number_continued") {
            d.more_continues.scene_number = matches!(v, "true" | "1" | "yes");
        }
        if let Some(sep) = settings.attr("scene_time_separator") {
            if !sep.trim().is_empty() && sep.len() <= 16 && !sep.contains(['\n', '\0']) {
                d.smart_types.time_separator = sep.into();
            }
        }
        if let Some(hf_first) = settings.attr("header_first_page") {
            d.header_footer.header_first_page = matches!(hf_first, "true" | "1" | "yes");
        }
        if let Some(ff_first) = settings.attr("footer_first_page") {
            d.header_footer.footer_first_page = matches!(ff_first, "true" | "1" | "yes");
        }
        if let Some(start) = settings
            .attr("pagenumber_start")
            .and_then(|s| s.parse::<u32>().ok())
        {
            d.header_footer.starting_page = start.max(1);
        }
    }

    let scene_style = root.child("styles").and_then(|styles| {
        styles.elements().find(|n| {
            n.name == "style"
                && n.attr("name")
                    .is_some_and(|name| styles::element_name(name) == "Scene Heading")
        })
    });
    let settings = root.child("settings");
    d.show_scene_numbers = flag(scene_style, "numbering")
        .or_else(|| flag(settings, "scene_numbering"))
        .unwrap_or(false);
    d.scene_numbers_locked = flag(scene_style, "number_locked")
        .or_else(|| flag(settings, "scenes_locked"))
        .unwrap_or(false);
    let scene_setting =
        |current, legacy| attr(scene_style, current).or_else(|| attr(settings, legacy));
    if let Some(start) = scene_setting("number_start", "scenenumber_start")
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|v| *v > 0)
    {
        d.scene_number_settings.start = start;
    }
    match scene_setting("number_position", "scenenumber_position") {
        Some("1") => d.scene_number_settings.show_right = false,
        Some("2") => d.scene_number_settings.show_left = false,
        _ => {}
    }
    if scene_setting("number_mode", "scenenumber_mode") == Some("AB1") {
        d.scene_number_settings.scheme = NumberScheme::Prefix;
    }
    if let Some(scene_style) = scene_style {
        d.writer_preferences.bold_scene_headings = flag(Some(scene_style), "bold").unwrap_or(false);
        d.writer_preferences.underline_scene_headings =
            flag(Some(scene_style), "underline").unwrap_or(false);
    }
    if let Some(scene) = d.element_definition("Scene Heading") {
        d.writer_preferences.scene_heading_spacing =
            scene.space_before.round().clamp(1.0, 2.0) as u8;
    }
    for (field, name, align, legacy) in [
        (
            &mut d.header_footer.header,
            "page_header",
            "header_alignment",
            Some("pagenumber_format"),
        ),
        (
            &mut d.header_footer.footer,
            "page_footer",
            "footer_alignment",
            None,
        ),
    ] {
        if let Some(text) =
            attr(settings, name).or_else(|| legacy.and_then(|key| attr(settings, key)))
        {
            let text = text.trim_start_matches(' ').replace('#', "{{Page}}");
            *field = if text.is_empty() || text.contains('\t') {
                text
            } else {
                let indent = match attr(settings, align) {
                    Some("1" | "left") => "",
                    Some("2" | "center") => "\t",
                    _ => "\t\t",
                };
                format!("{indent}{text}")
            };
        }
    }
    if attr(settings, "page_header").is_some() || attr(settings, "pagenumber_format").is_some() {
        d.header_footer.show_header =
            !d.header_footer.header.is_empty() && flag(settings, "page_numbering") != Some(false);
    }
    if attr(settings, "page_footer").is_some() {
        d.header_footer.show_footer = !d.header_footer.footer.is_empty();
    }
    if let Some(show) = flag(settings, "pagenumber_first") {
        d.header_footer.header_first_page = flag(settings, "header_first_page").unwrap_or(show);
    }
}

fn write_scene_number_style(out: &mut String, doc: &Document) {
    let settings = &doc.scene_number_settings;
    put_attr(
        out,
        "numbering",
        if doc.show_scene_numbers {
            "true"
        } else {
            "false"
        },
    );
    put_attr(
        out,
        "number_locked",
        if doc.scene_numbers_locked {
            "true"
        } else {
            "false"
        },
    );
    put_attr(out, "number_start", &settings.start.to_string());
    put_attr(
        out,
        "number_position",
        match (settings.show_left, settings.show_right) {
            (true, false) => "1",
            (false, true) => "2",
            _ => "3",
        },
    );
    put_attr(
        out,
        "number_mode",
        match settings.scheme {
            NumberScheme::Suffix => "1AB",
            NumberScheme::Prefix => "AB1",
        },
    );
}

fn write_page_text(out: &mut String, text: &str, content_key: &str, alignment_key: &str) {
    let text = text
        .replace("{{Page}}", "#")
        .replace("{{Collated Revisions}}", "")
        .replace("{{Active Revision}}", "");
    let text = text.trim_end_matches('\t');
    let (alignment, content) =
        if let Some(right) = text.strip_prefix("\t\t").filter(|s| !s.contains('\t')) {
            ("3", right)
        } else if let Some(center) = text.strip_prefix('\t').filter(|s| !s.contains('\t')) {
            ("2", center)
        } else {
            ("1", text)
        };
    put_attr(out, content_key, content);
    put_attr(out, alignment_key, alignment);
}

fn read_title_page(root: &Node, legacy: bool) -> (TitlePage, bool) {
    let mut title = TitlePage::default();
    let mut has_content = false;

    if let Some(info) = root.child("info") {
        for (field, keys) in [
            (TitleField::Title, &["title"][..]),
            (TitleField::Credit, &["written_by"][..]),
            (TitleField::Author, &["author", "authors"][..]),
            (TitleField::Source, &["subtitle", "source"][..]),
            (TitleField::Contact, &["contact", "copyright"][..]),
            (TitleField::DraftDate, &["drafts", "draft"][..]),
        ] {
            if let Some(value) = keys
                .iter()
                .find_map(|key| info.attr(key).filter(|v| !v.trim().is_empty()))
            {
                *title.text_mut(field) = value.trim().into();
                has_content = true;
                if let Some(markup) = info.attr(&format!("{}_format", keys[0])) {
                    let mut format = title.format(field);
                    format.style.bold = markup.contains("<b>");
                    format.style.italic = markup.contains("<i>");
                    format.style.underline = markup.contains("<u>");
                    title.set_format(field, format);
                }
            }
        }
    }

    let Some(tp) = root.child("titlepage") else {
        return if has_content {
            (title, true)
        } else {
            (Document::default().title_page, false)
        };
    };

    let mut tp_title = TitlePage::default();
    let mut tp_has_any = false;
    let mut ordinal = 0;
    let mut previous_field = None;
    let mut present = BTreeSet::new();

    for p in tp.elements().filter(|n| n.name == "para") {
        let style_node = p.child("style");
        let inherited = styles::emphasis(style_node, TextStyle::default());
        let (raw_text, mut text_style, _) = extract_paragraph(p, inherited, legacy, |_, _| {});
        let bookmark = p.attr("bookmark").unwrap_or("");
        let explicit_field = title_bookmark(bookmark);
        if raw_text.trim().is_empty() && explicit_field.is_none() {
            previous_field = None;
            continue;
        }
        tp_has_any = true;
        let align_attr = attr(style_node, "align");
        let inferred = map_title_heuristic(raw_text.trim(), align_attr, ordinal);
        let field = explicit_field.unwrap_or_else(|| match (previous_field, inferred) {
            // Adjacent title or author lines can share one bookmark. Credit and metadata
            // markers still take precedence when they identify the next field.
            (Some(previous), TitleField::Author | TitleField::DraftDate)
                if previous == TitleField::Author =>
            {
                previous
            }
            (Some(TitleField::Title), TitleField::Title | TitleField::Author) => TitleField::Title,
            _ => inferred,
        });
        let alignment = align_attr
            .and_then(styles::alignment)
            .unwrap_or_else(|| TitleFormat::for_field(field).alignment);
        let strikethrough = text_style.strikethrough;
        text_style.strikethrough = false;
        let format = TitleFormat {
            style: text_style,
            alignment,
            strikethrough,
            uppercase: flag(style_node, "allcaps").unwrap_or(false),
        };
        if !present.insert(field) {
            tp_title.text_mut(field).push('\n');
        } else {
            tp_title.set_format(field, format);
        }
        tp_title.text_mut(field).push_str(&raw_text);
        previous_field = Some(field);
        ordinal += 1;
    }

    if tp_has_any {
        for field in TitleField::ALL {
            if !present.contains(&field) {
                *tp_title.text_mut(field) = title.text(field).into();
                tp_title.set_format(field, title.format(field));
            }
        }
        (tp_title, true)
    } else if has_content {
        (title, true)
    } else {
        (Document::default().title_page, false)
    }
}

fn title_bookmark(bookmark: &str) -> Option<TitleField> {
    bookmark
        .split(';')
        .find_map(|part| match part.trim().to_ascii_lowercase().as_str() {
            "title" => Some(TitleField::Title),
            "credit" | "written by" => Some(TitleField::Credit),
            "author" | "authors" => Some(TitleField::Author),
            "source" | "subtitle" => Some(TitleField::Source),
            "draft" | "draft date" | "date" => Some(TitleField::DraftDate),
            "contact" | "copyright" => Some(TitleField::Contact),
            _ => None,
        })
}

fn map_title_heuristic(text: &str, align: Option<&str>, ordinal: usize) -> TitleField {
    let lower = text.to_lowercase();
    if lower.starts_with("written by")
        || lower == "by"
        || lower.starts_with("by ")
        || lower.starts_with("screenplay by")
        || lower.starts_with("teleplay by")
        || lower.starts_with("story by")
    {
        return TitleField::Credit;
    }
    if lower.starts_with("based on") || lower.starts_with("adapted from") {
        return TitleField::Source;
    }
    if lower.contains('@')
        || lower.contains("phone")
        || lower.contains("tel:")
        || lower.contains("contact:")
        || lower.contains("email:")
        || lower.contains("copyright")
        || lower.contains('©')
        || (lower.chars().filter(|c| c.is_ascii_digit()).count() >= 7 && ordinal >= 2)
        || (align == Some("left") && ordinal >= 3)
    {
        return TitleField::Contact;
    }
    if lower.contains("draft")
        || lower.contains("revised")
        || lower.contains("january")
        || lower.contains("february")
        || lower.contains("march")
        || lower.contains("april")
        || lower.contains("may")
        || lower.contains("june")
        || lower.contains("july")
        || lower.contains("august")
        || lower.contains("september")
        || lower.contains("october")
        || lower.contains("november")
        || lower.contains("december")
    {
        return TitleField::DraftDate;
    }
    match ordinal {
        0 => TitleField::Title,
        1 => TitleField::Credit,
        2 => TitleField::Author,
        3 => TitleField::DraftDate,
        _ => TitleField::Contact,
    }
}

fn read_smart_lists(root: &Node, d: &mut Document) {
    let Some(lists) = root.child("lists") else {
        return;
    };

    for (category, container_name, item_name) in [
        (SmartCategory::Characters, "characters", "character"),
        (SmartCategory::Locations, "locations", "location"),
        (SmartCategory::SceneIntros, "scene_intros", "scene_intro"),
        (SmartCategory::Times, "scene_times", "scene_time"),
        (SmartCategory::Extensions, "extensions", "extension"),
        (SmartCategory::Transitions, "transitions", "transition"),
    ] {
        let Some(container) = lists.child(container_name) else {
            continue;
        };
        let mut seen = BTreeSet::new();
        let mut items = Vec::new();
        for node in container.elements().filter(|n| n.name == item_name) {
            let raw = node
                .attr("name")
                .map(str::to_owned)
                .unwrap_or_else(|| node.text());
            let val = raw.trim();
            if val.is_empty()
                || val.len() > 256
                || val.contains(['\n', '\r', '\0'])
                || items.len() >= 4096
            {
                continue;
            }
            if seen.insert(val.to_uppercase()) {
                items.push(val.to_string());
            }
        }
        if !items.is_empty() {
            *d.smart_types.list_mut(category) = items;
        }
    }
}

pub fn read_xml(xml: &str) -> Result<Document> {
    let root = parse_xml(xml)?;
    // Fade In XML stores style definitions, revision sets, page geometry, and paragraph runs
    // separately; build those shared settings before translating each paragraph node.
    let geometry = Geometry::read(&root);
    let raw_paras = root
        .child("paragraphs")
        .ok_or_else(|| invalid("missing paragraphs"))?;
    let legacy = root
        .attr("version")
        .is_some_and(|v| matches!(v, "12" | "1.2"));
    let mut d = Document {
        element_definitions: styles::read_definitions(&root, &geometry),
        paragraphs: Vec::new(),
        next_id: 1,
        ..Document::default()
    };
    let mut revision_ids = revisions::read_sets(&root, &mut d)?;
    let mut awaiting_second = false;
    let mut locked_labels = BTreeSet::new();
    let pages_locked = flag(root.child("settings"), "pages_locked") == Some(true);

    for p_node in raw_paras.elements().filter(|n| n.name == "para") {
        if d.paragraphs.len() >= scrupulous_studio_doc::MAX_PARAGRAPHS {
            return Err(invalid("too many script paragraphs"));
        }

        let style_node = p_node.child("style");
        let name = styles::element_name(
            base_style(style_node)
                .or_else(|| attr(style_node, "name"))
                .unwrap_or("Action"),
        );
        let def = d.element_definition(name);
        let mut kind = def
            .map(|def| def.kind())
            .or_else(|| styles::element_kind(name))
            .unwrap_or(Element::Action);
        let named_element = def.is_some() && !Element::EDITABLE.iter().any(|k| k.label() == name);
        let font_size = def.map_or(12.0, |def| def.font_size);
        let base_emphasis = def.map_or(TextStyle::default(), |def| def.style);
        let inherited = styles::emphasis(style_node, base_emphasis);
        let mut runs = Vec::new();
        let mut offset = 0;
        let (text, run_style, style_ranges) =
            extract_paragraph(p_node, inherited, legacy, |revision, content| {
                let end = offset + content.chars().count();
                if end > offset
                    && let Some(index) = revision.filter(|v| *v >= 0)
                {
                    runs.push((offset, end, index));
                }
                offset = end;
            });

        if !named_element {
            if flag(style_node, "pagebreakbefore") == Some(true) && text.trim().is_empty() {
                kind = Element::PageBreak;
            } else if matches!(name, "Action" | "General")
                && attr(style_node, "align").and_then(styles::alignment)
                    == Some(TitleAlignment::Center)
            {
                kind = Element::Centered;
            }
        }

        let id = d.allocate_id()?;
        let mut paragraph = Paragraph::new(id, kind, text);
        paragraph.definition = named_element.then(|| name.into());
        paragraph.style = run_style;
        paragraph.style_override = run_style != base_emphasis || !style_ranges.is_empty();
        paragraph.style_ranges = style_ranges;
        paragraph.format_override = styles::read_override(style_node, kind, &geometry, font_size);
        if kind == Element::Character {
            // Older files flag the first cue only. Fade In 5 can flag both.
            paragraph.dual = awaiting_second;
            awaiting_second = !awaiting_second
                && flag(style_node, "dualdialogue").or_else(|| flag(Some(p_node), "dualdialogue"))
                    == Some(true);
        } else if !matches!(kind, Element::Dialogue | Element::Parenthetical) {
            awaiting_second = false;
        }

        if kind == Element::SceneHeading {
            paragraph.scene_number = p_node
                .attr("number")
                .or_else(|| p_node.attr("scene_number"))
                .map(str::trim)
                .filter(|v| !v.is_empty() && v.len() <= 32 && !v.contains(['\n', '\r', '\0']))
                .map(str::to_owned);
            paragraph.omitted = flag(Some(p_node), "omitted").unwrap_or(false);
        }
        if let Some(synopsis) = p_node.attr("synopsis") {
            paragraph.synopsis = synopsis.into();
        }
        if let Some(color) = p_node.attr("synopsis_color").and_then(parse_hex_color) {
            paragraph.color = color;
        }
        if let Some(text) = p_node.attr("note").filter(|v| !v.trim().is_empty()) {
            let (resolved, text) = text
                .strip_prefix("[Resolved] ")
                .map_or((false, text), |v| (true, v));
            let note_id = d.allocate_id()?;
            d.notes.push(Note {
                id: note_id,
                paragraph: id,
                text: text.into(),
                resolved,
            });
        }
        if pages_locked
            && let Some(label) = p_node
                .attr("page_number")
                .filter(|v| !v.is_empty() && v.len() <= 32 && !v.contains(['\r', '\n', '\0']))
            && locked_labels.insert(label)
        {
            d.locked_pages.push(scrupulous_studio_doc::LockedPage {
                paragraph: id,
                offset: 0,
                label: label.into(),
                level: 0,
            });
        }
        revisions::read_annotations(&mut paragraph, p_node, &runs, &mut revision_ids, &mut d)?;
        d.paragraphs.push(paragraph);
    }

    // Fade In supplies the parentheses for a contiguous parenthetical block.
    for i in 0..d.paragraphs.len() {
        let previous = i > 0 && d.paragraphs[i - 1].kind == Element::Parenthetical;
        let next = d
            .paragraphs
            .get(i + 1)
            .is_some_and(|p| p.kind == Element::Parenthetical);
        let p = &mut d.paragraphs[i];
        if p.kind != Element::Parenthetical || p.text.trim().is_empty() {
            continue;
        }
        if !previous && !p.text.trim_start().starts_with('(') {
            p.text.insert(0, '(');
            for range in &mut p.style_ranges {
                range.start += 1;
                range.end += 1;
            }
            for range in &mut p.revision_ranges {
                range.start += 1;
                range.end += 1;
            }
            for mark in &mut p.deletion_marks {
                mark.offset += 1;
            }
        }
        if !next && !p.text.trim_end().ends_with(')') {
            p.text.push(')');
        }
    }

    if d.paragraphs.is_empty() {
        let id = d.allocate_id()?;
        d.paragraphs.push(Paragraph::new(id, Element::Action, ""));
    }

    read_settings(&root, &mut d);
    let numbered = d.paragraphs.iter().any(|p| p.scene_number.is_some());
    let scene_style = root.child("styles").and_then(|styles| {
        styles.elements().find(|n| {
            n.attr("name")
                .is_some_and(|name| styles::element_name(name) == "Scene Heading")
        })
    });
    if numbered {
        let settings = root.child("settings");
        if flag(scene_style, "numbering")
            .or_else(|| flag(settings, "scene_numbering"))
            .is_none()
        {
            d.show_scene_numbers = true;
        }
        if flag(scene_style, "number_locked")
            .or_else(|| flag(settings, "scenes_locked"))
            .is_none()
        {
            d.scene_numbers_locked = true;
        }
    }

    (d.title_page, d.include_title_page) = read_title_page(&root, legacy);
    read_smart_lists(&root, &mut d);
    read_spelling(&root, &mut d);
    d.validate()?;
    Ok(d)
}

fn read_spelling(root: &Node, doc: &mut Document) {
    let Some(spelling) = root.child("spelling") else {
        return;
    };
    for (name, dictionary) in [
        (
            "user_dictionary",
            &mut doc.writer_preferences.personal_dictionary,
        ),
        ("ignored", &mut doc.writer_preferences.ignored_words),
    ] {
        let Some(list) = spelling.child(name) else {
            continue;
        };
        let mut seen = BTreeSet::new();
        for word in list
            .elements()
            .filter(|n| n.name == "entry")
            .filter_map(|n| n.attr("word"))
        {
            if word.chars().count() <= 64
                && word.chars().any(char::is_alphanumeric)
                && word.chars().all(|c| !c.is_whitespace() && !c.is_control())
                && seen.insert(word.to_lowercase())
            {
                dictionary.push(word.into());
                if dictionary.len() == 500 {
                    break;
                }
            }
        }
    }
}

pub(crate) fn looks_like_xml(text: &str) -> bool {
    let prefix = text.trim_start_matches('\u{feff}').trim_start();
    let mut reader = Reader::from_str(prefix);
    loop {
        match reader.read_event() {
            Ok(Event::Start(root) | Event::Empty(root)) => {
                return root.name().as_ref().eq_ignore_ascii_case("document")
                    && (text.contains("Open Screenplay Format document")
                        || text.contains("<paragraphs"));
            }
            Ok(Event::Decl(_) | Event::Comment(_) | Event::PI(_) | Event::DocType(_)) => {}
            Ok(Event::Text(text)) if text.as_ref().trim().is_empty() => {}
            _ => return false,
        }
    }
}

pub(crate) fn is_document_xml(path: &str) -> bool {
    let path = path.trim_start_matches('/');
    let (directory, name) = path.rsplit_once('/').unwrap_or(("", path));
    name.eq_ignore_ascii_case("document.xml")
        && !directory
            .split('/')
            .any(|component| component.eq_ignore_ascii_case("word"))
}

pub fn read(bytes: &[u8]) -> Result<Document> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(invalid("file exceeds 16 MiB"));
    }
    if !bytes.starts_with(b"PK\x03\x04") {
        return read_xml(&decode_text(bytes));
    }

    let paths = zip::list_entry_paths(bytes).map_err(invalid)?;
    let xml_path = paths
        .iter()
        .find(|p| {
            p.trim_start_matches('/')
                .eq_ignore_ascii_case("document.xml")
        })
        .or_else(|| paths.iter().find(|p| is_document_xml(p)));
    if let Some(path) = xml_path {
        return read_xml(&read_part(bytes, path, MAX_FILE_BYTES)?);
    }
    // Some converters use an alternate filename for their XML payload.
    let mut remaining = MAX_FILE_BYTES;
    for path in paths
        .iter()
        .filter(|p| {
            let extension = p.rsplit_once('.').map(|(_, ext)| ext);
            extension.is_some_and(|ext| {
                ext.eq_ignore_ascii_case("osf") || ext.eq_ignore_ascii_case("xml")
            }) && !p.to_ascii_lowercase().starts_with("word/")
        })
        .take(32)
    {
        let xml = read_part(bytes, path, remaining)?;
        remaining = remaining
            .checked_sub(xml.len())
            .ok_or_else(|| invalid("XML parts exceed 16 MiB"))?;
        if let Ok(doc) = read_xml(&xml) {
            return Ok(doc);
        }
    }
    Err(invalid("missing document.xml in .fadein archive"))
}

fn read_part(bytes: &[u8], path: &str, limit: usize) -> Result<String> {
    let mut selected = false;
    let parts = zip::unpack_selected(bytes, limit, limit, |name| {
        let include = !selected && name == path;
        selected |= include;
        include
    })
    .map_err(invalid)?;
    let part = parts
        .first()
        .ok_or_else(|| invalid("missing XML package part"))?;
    Ok(decode_text(&part.data))
}

pub fn write_xml(doc: &Document) -> String {
    write_document_xml(doc, include_title_by_default(doc))
}

fn include_title_by_default(doc: &Document) -> bool {
    let title = &doc.title_page;
    doc.include_title_page
        || TitleField::ALL.into_iter().any(|field| {
            let text = title.text(field).trim();
            !text.is_empty()
                && match field {
                    TitleField::Title => text != "Untitled Screenplay",
                    TitleField::Credit => text != "Written by",
                    _ => true,
                }
        })
}

fn write_document_xml(doc: &Document, include_title_page: bool) -> String {
    let doc = crate::project_export_emphasis(doc);
    let doc = doc.as_ref();
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<document type=\"Open Screenplay Format document\" version=\"50\">\n");
    let revisions = revisions::export_indices(doc);
    let page_count = scrupulous_studio_layout::paginate(doc).pages.len().max(1);
    let uuid = uuid::Uuid::new_v4();
    let draft_uuid = uuid::Uuid::new_v4();
    let _ = writeln!(
        out,
        "  <info uuid=\"{uuid}\" draft_uuid=\"{draft_uuid}\" pagecount=\"{page_count}\"/>"
    );

    let (page_width, page_height) = match doc.paper {
        Paper::Letter => (2159, 2794),
        Paper::A4 => (2100, 2970),
        Paper::Legal => (2159, 3556),
        Paper::A5 => (1480, 2100),
        Paper::B5 => (1760, 2500),
    };
    let geometry = Geometry::for_export(page_width);
    let _ = write!(
        out,
        "  <settings page_width=\"{page_width}\" page_height=\"{page_height}\" margin_top=\"254\" margin_bottom=\"254\" margin_left=\"381\" margin_right=\"254\" normal_linesperinch=\"6.0\""
    );
    for (key, value) in [
        ("dialogue_continues", doc.more_continues.dialogue_continued),
        ("dialogue_pagebreaks", doc.more_continues.dialogue_more),
        (
            "scenes_continue",
            doc.more_continues.scene_bottom || doc.more_continues.scene_top,
        ),
        ("number_continued", doc.more_continues.scene_number),
        ("header_first_page", doc.header_footer.header_first_page),
        ("footer_first_page", doc.header_footer.footer_first_page),
        (
            "pages_locked",
            doc.locked_pages.iter().any(|lock| lock.offset == 0),
        ),
        ("revision_mode", doc.revision_settings.enabled),
    ] {
        put_attr(&mut out, key, if value { "true" } else { "false" });
    }
    let continued = doc
        .more_continues
        .scene_top_text
        .trim_end_matches(':')
        .trim_matches(['(', ')']);
    for (key, value) in [
        (
            "cont_text",
            doc.more_continues.dialogue_continued_text.as_str(),
        ),
        ("more_text", doc.more_continues.dialogue_more_text.as_str()),
        (
            "continued_text",
            if continued.is_empty() {
                "CONTINUED"
            } else {
                continued
            },
        ),
        (
            "scene_time_separator",
            doc.smart_types.time_separator.as_str(),
        ),
    ] {
        put_attr(&mut out, key, value);
    }
    for (visible, text, key, align) in [
        (
            doc.header_footer.show_header,
            &doc.header_footer.header,
            "page_header",
            "header_alignment",
        ),
        (
            doc.header_footer.show_footer,
            &doc.header_footer.footer,
            "page_footer",
            "footer_alignment",
        ),
    ] {
        write_page_text(&mut out, if visible { text } else { "" }, key, align);
    }
    put_attr(
        &mut out,
        "pagenumber_start",
        &doc.header_footer.starting_page.max(1).to_string(),
    );
    put_attr(&mut out, "pagenumber_mode", "1AB");
    let active = doc
        .active_revision
        .and_then(|id| revisions.get(&id))
        .map_or_else(|| "-1".to_owned(), usize::to_string);
    put_attr(&mut out, "revision", &active);
    put_attr(&mut out, "document_revision", "-1");
    put_attr(
        &mut out,
        "show_revisions",
        match doc.revision_settings.display {
            scrupulous_studio_doc::RevisionDisplay::None => "none",
            scrupulous_studio_doc::RevisionDisplay::Active => "selected",
            _ => "all",
        },
    );
    put_attr(
        &mut out,
        "selected_revisions",
        if active == "-1" { "" } else { &active },
    );
    out.push_str("/>\n");

    styles::write_definitions(&mut out, doc, &geometry);

    // Pre-identify first speakers of dual dialogue pairs so both first and second Character cues
    // receive `dualdialogue="1"` (matching Fade In 5's native representation).
    let mut dual_char_indices = BTreeSet::new();
    for (idx, p) in doc.paragraphs.iter().enumerate() {
        if p.kind == Element::Character && p.dual {
            // Walk backwards to find the preceding Character cue
            for prev_idx in (0..idx).rev() {
                let prev = &doc.paragraphs[prev_idx];
                if prev.kind == Element::Character {
                    dual_char_indices.insert(prev_idx);
                    dual_char_indices.insert(idx);
                    break;
                } else if !matches!(prev.kind, Element::Dialogue | Element::Parenthetical) {
                    break;
                }
            }
        }
    }

    let mut notes_by_paragraph = BTreeMap::<Id, Vec<&Note>>::new();
    for note in &doc.notes {
        if !note.text.trim().is_empty() {
            notes_by_paragraph
                .entry(note.paragraph)
                .or_default()
                .push(note);
        }
    }
    let page_labels: BTreeMap<_, _> = doc
        .locked_pages
        .iter()
        .filter(|lock| lock.offset == 0)
        .map(|lock| (lock.paragraph, lock.label.as_str()))
        .collect();
    out.push_str("  <paragraphs>\n");
    for (idx, p) in doc.paragraphs.iter().enumerate() {
        out.push_str("    <para");
        if let Some(num) = p.scene_number.as_deref().filter(|s| !s.is_empty()) {
            put_attr(&mut out, "number", num);
        }
        if p.omitted && p.kind == Element::SceneHeading {
            put_attr(&mut out, "omitted", "1");
        }
        if let Some(label) = page_labels.get(&p.id) {
            put_attr(&mut out, "page_number", label);
        }
        if !p.synopsis.is_empty() {
            put_attr(&mut out, "synopsis", &p.synopsis);
        }
        if p.color != Color::default() {
            put_attr(&mut out, "synopsis_color", &color_hex(p.color));
        }
        if let Some(notes) = notes_by_paragraph.get(&p.id) {
            let mut value = String::new();
            if notes.iter().all(|note| note.resolved) {
                value.push_str("[Resolved] ");
            }
            for (i, note) in notes.iter().enumerate() {
                if i != 0 {
                    value.push('\n');
                }
                value.push_str(&note.text);
            }
            put_attr(&mut out, "note", &value);
        }
        out.push_str(">\n      <style");
        put_attr(&mut out, "basestyle", styles::paragraph_style(p));
        if dual_char_indices.contains(&idx) {
            put_attr(&mut out, "dualdialogue", "1");
        }
        styles::write_override(&mut out, p, doc, &geometry);
        out.push_str("/>\n");

        let mut text = if p.kind == Element::PageBreak {
            ""
        } else {
            &p.text
        };
        let mut removed_prefix = 0;
        if p.kind == Element::Parenthetical {
            let previous = idx > 0 && doc.paragraphs[idx - 1].kind == Element::Parenthetical;
            let next = doc
                .paragraphs
                .get(idx + 1)
                .is_some_and(|p| p.kind == Element::Parenthetical);
            if !previous && let Some(stripped) = text.strip_prefix('(') {
                text = stripped;
                removed_prefix = 1;
            }
            if !next {
                text = text.strip_suffix(')').unwrap_or(text);
            }
        }
        let style = if p.style_override {
            p.style
        } else {
            doc.paragraph_style(p)
        };
        revisions::write_runs(
            &mut out,
            p,
            text,
            removed_prefix,
            style,
            p.style_override || p.kind == Element::Centered,
            &revisions,
        );
        out.push_str("    </para>\n");
    }
    out.push_str("  </paragraphs>\n");

    write_title_page(&mut out, doc, include_title_page);
    out.push_str("  <a_pages/>\n");
    out.push_str("  <spelling language=\"en_US\">\n");
    for (key, words) in [
        (
            "user_dictionary",
            &doc.writer_preferences.personal_dictionary,
        ),
        ("ignored", &doc.writer_preferences.ignored_words),
    ] {
        let _ = writeln!(out, "    <{key}>");
        for word in words {
            out.push_str("      <entry");
            put_attr(&mut out, "word", word);
            out.push_str("/>\n");
        }
        let _ = writeln!(out, "    </{key}>");
    }
    out.push_str("  </spelling>\n");

    out.push_str("  <lists>\n");
    for (category, container_name, item_name) in [
        (SmartCategory::Characters, "characters", "character"),
        (SmartCategory::Locations, "locations", "location"),
        (SmartCategory::SceneIntros, "scene_intros", "scene_intro"),
        (SmartCategory::Times, "scene_times", "scene_time"),
        (SmartCategory::Extensions, "extensions", "extension"),
        (SmartCategory::Transitions, "transitions", "transition"),
    ] {
        out.push_str(&format!("    <{container_name}>\n"));
        let list = doc.smart_types.list(category);
        if category == SmartCategory::Characters && list.is_empty() {
            for name in doc.characters().keys() {
                if !name.is_empty() {
                    out.push_str(&format!(
                        "      <{item_name} name=\"{}\"/>\n",
                        xml_escape(name)
                    ));
                }
            }
        } else {
            for item in list {
                out.push_str(&format!(
                    "      <{item_name} name=\"{}\"/>\n",
                    xml_escape(item)
                ));
            }
        }
        out.push_str(&format!("    </{container_name}>\n"));
    }
    revisions::write_sets(&mut out, doc, &revisions);
    out.push_str("    <tag_categories/>\n");
    out.push_str("    <highlight_rules/>\n");
    out.push_str("  </lists>\n");
    out.push_str("</document>\n");
    out
}

fn write_title_page(out: &mut String, doc: &Document, include_title_page: bool) {
    if !include_title_page {
        out.push_str("  <titlepage/>\n");
        return;
    }
    out.push_str("  <titlepage>\n");
    let empty_line = "    <para><style basestyle=\"(Title Page Text)\"/><text/></para>\n";
    let page_lines = (doc.paper.size().1 / 12.0).round() as usize;
    let mut current_line = 0;
    for (field, bookmark) in [
        (TitleField::Title, "Title"),
        (TitleField::Credit, "Credit"),
        (TitleField::Author, "Author"),
        (TitleField::Source, "Source"),
        (TitleField::DraftDate, "Draft"),
        (TitleField::Contact, "Contact"),
    ] {
        let text = doc.title_page.text(field);
        if text.is_empty() {
            continue;
        }
        let lines = text.split('\n').count();
        let target = (field.position() * page_lines as f32).round() as usize;
        let target = target.saturating_sub(6 + lines.saturating_sub(1));
        while current_line < target {
            out.push_str(empty_line);
            current_line += 1;
        }
        let format = doc.title_page.format(field);
        let mut style = format.style;
        style.strikethrough |= format.strikethrough;
        for line in text.split('\n') {
            out.push_str("    <para");
            put_attr(out, "bookmark", bookmark);
            out.push_str(">\n      <style basestyle=\"(Title Page Text)\"");
            put_attr(out, "align", styles::alignment_name(format.alignment));
            if format.uppercase {
                put_attr(out, "allcaps", "1");
            }
            out.push_str("/>\n");
            revisions::write_run(out, line, style, true, None);
            out.push_str("    </para>\n");
            current_line += 1;
        }
    }
    out.push_str("  </titlepage>\n");
}

pub fn write(doc: &Document) -> Result<Vec<u8>> {
    write_with_title_page(doc, None)
}

pub(crate) fn write_with_title_page(
    doc: &Document,
    include_title_page: Option<bool>,
) -> Result<Vec<u8>> {
    // Fade In's .fadein interchange is a ZIP containing document.xml; the boolean controls
    // whether a title page is serialized when export options override the document preference.
    let xml = write_document_xml(
        doc,
        include_title_page.unwrap_or_else(|| include_title_by_default(doc)),
    );
    if xml.len() > MAX_FILE_BYTES {
        return Err(invalid("exported XML exceeds 16 MiB"));
    }
    if !xml.chars().all(valid_xml_character) {
        return Err(invalid(
            "export contains a character XML 1.0 cannot represent",
        ));
    }
    zip::pack(&[("document.xml", xml.as_bytes(), true)])
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn mixed_text_runs_follow_parenthetical_offsets_and_round_trip() {
        let xml = r#"<document type="Open Screenplay Format document" version="50">
            <paragraphs><para><style basestyle="Parenthetical"/>
            <text bold="1">à voix</text><text italic="1"> basse</text>
            </para></paragraphs></document>"#;
        let imported = read_xml(xml).unwrap();
        let reopened = read(&write(&imported).unwrap()).unwrap();
        for document in [&imported, &reopened] {
            let paragraph = &document.paragraphs[0];
            assert_eq!(paragraph.text, "(à voix basse)");
            let style = |offset| {
                TextStyleRange::at(&paragraph.style_ranges, offset)
                    .unwrap_or_else(|| document.paragraph_style(paragraph))
            };
            assert!(style(1).bold && !style(1).italic);
            assert!(!style(8).bold && style(8).italic);
        }
    }

    #[test]
    fn page_dimensions_round_trip_for_every_standard_paper_size() {
        for paper in Paper::ALL {
            let mut document = Document::default();
            document.paper = *paper;
            let reopened = read(&write(&document).unwrap()).unwrap();
            assert_eq!(reopened.paper, *paper);
        }
    }

    #[test]
    fn fadein_title_page_notes_synopses_and_scene_numbers_round_trip() {
        let mut d = Document::default();
        d.include_title_page = true;
        d.title_page.title = "THE WAFFLE HOUSE INDEX".into();
        d.title_page.credit = "Written by".into();
        d.title_page.author = "J. Writer".into();
        d.title_page.source = "Based on a true storm".into();
        d.title_page.draft_date = "October 2026".into();
        d.title_page.contact = "jwriter@example.com".into();
        d.paper = Paper::A4;
        d.show_scene_numbers = true;
        d.scene_numbers_locked = true;

        let id1 = d.allocate_id().unwrap();
        let mut p1 = Paragraph::new(id1, Element::SceneHeading, "INT. WAFFLE HOUSE - NIGHT");
        p1.scene_number = Some("1A".into());
        p1.synopsis = "Jane arrives at the glowing diner.".into();

        let id2 = d.allocate_id().unwrap();
        let mut p2 = Paragraph::new(id2, Element::Action, "Neon buzzes in the rain.");
        p2.style = TextStyle {
            bold: true,
            italic: true,
            underline: false,
            strikethrough: false,
            ..Default::default()
        };
        p2.style_override = true;

        let id3 = d.allocate_id().unwrap();
        let p3 = Paragraph::new(id3, Element::Centered, "ACT ONE");

        let id4 = d.allocate_id().unwrap();
        let p4 = Paragraph::new(id4, Element::Character, "JANE");
        let id5 = d.allocate_id().unwrap();
        let p5 = Paragraph::new(id5, Element::Dialogue, "Coffee, black.");
        let id6 = d.allocate_id().unwrap();
        let mut p6 = Paragraph::new(id6, Element::Character, "TOMMY");
        p6.dual = true;
        let id7 = d.allocate_id().unwrap();
        let p7 = Paragraph::new(id7, Element::Dialogue, "Coming right up.");

        d.paragraphs = vec![p1, p2, p3, p4, p5, p6, p7];

        let note_id = d.allocate_id().unwrap();
        d.notes.push(Note {
            id: note_id,
            paragraph: id2,
            text: "Check rain SFX.".into(),
            resolved: false,
        });

        let bytes = write(&d).unwrap();
        let reopened = read(&bytes).unwrap();

        assert_eq!(reopened.paper, Paper::A4);
        assert!(reopened.show_scene_numbers);
        assert!(reopened.scene_numbers_locked);
        assert!(reopened.include_title_page);
        assert_eq!(reopened.title_page.title, "THE WAFFLE HOUSE INDEX");
        assert_eq!(reopened.title_page.credit, "Written by");
        assert_eq!(reopened.title_page.author, "J. Writer");
        assert_eq!(reopened.title_page.source, "Based on a true storm");
        assert_eq!(reopened.title_page.draft_date, "October 2026");
        assert_eq!(reopened.title_page.contact, "jwriter@example.com");

        assert_eq!(reopened.paragraphs.len(), 7);
        assert_eq!(reopened.paragraphs[0].scene_number.as_deref(), Some("1A"));
        assert_eq!(
            reopened.paragraphs[0].synopsis,
            "Jane arrives at the glowing diner."
        );
        assert!(reopened.paragraphs[1].style.bold);
        assert!(reopened.paragraphs[1].style.italic);
        assert_eq!(reopened.paragraphs[2].kind, Element::Centered);
        assert_eq!(reopened.paragraphs[2].text, "ACT ONE");
        assert!(!reopened.paragraphs[3].dual);
        assert!(reopened.paragraphs[5].dual);

        assert_eq!(reopened.notes.len(), 1);
        assert_eq!(reopened.notes[0].paragraph, reopened.paragraphs[1].id);
        assert_eq!(reopened.notes[0].text, "Check rain SFX.");
    }

    #[test]
    fn native_osf_preserves_custom_styles_revisions_and_page_settings() {
        let xml = r##"<?xml version="1.0"?>
<document type="Open Screenplay Format document" version="40">
  <settings page_width="2100" page_height="2970" margin_left="317" margin_right="317"
    page_header="DRAFT #." header_alignment="2" header_first_page="true"
    page_footer="Confidential" footer_alignment="1" pagenumber_start="7" pages_locked="true"
    revision="2" revision_mode="true" show_revisions="all"/>
  <styles>
    <style name="Stage Cue" basestyle="Dialogue" style_enter="Character" bold="1"
      align="right" leftindent="191" rightindent="513" linespacing="1.5" size="15"/>
    <style name="Scene Heading" numbering="true" number_locked="false" number_start="9" number_position="2"/>
  </styles>
  <paragraphs>
    <para number="9" omitted="1" page_number="7">
      <style basestyle="Scene Heading" pagebreakbefore="1"/><text>INT. LAB - NIGHT</text>
    </para>
    <para note="[Resolved] First line&#10;Second line" synopsis="Line 1&#10;Line 2" synopsis_color="#40A0FF">
      <style basestyle="Stage Cue" rightindent="513" linespacing="2"/>
      <text bold="0">𐐷</text><text revision="2" bold="0">é</text><text bold="0">&lt;b&gt;literal&lt;/b&gt;</text>
      <marks><mark at="2" revision="2"/></marks>
    </para>
    <para><style basestyle="Action" pagebreakbefore="1"/><text/></para>
  </paragraphs>
  <titlepage>
    <para bookmark="Title"><style allcaps="1" align="right"/><text strikethrough="1">The lab</text></para>
    <para bookmark="Title"><text>Part two</text></para>
    <para bookmark="Author"><text>Alex</text></para>
  </titlepage>
  <spelling><user_dictionary><entry word="Échantillon"/></user_dictionary></spelling>
  <lists><revision_colors>
    <revision_color name="Pink" index="2" color_name="Pink" color_index="2" mark="*"/>
  </revision_colors></lists>
</document>"##;
        let original = read_xml(xml).unwrap();
        let archive = crate::encode_format(crate::ExportFormat::FadeIn, &original).unwrap();
        let reopened = crate::decode(std::path::Path::new("roundtrip.fadein"), &archive).unwrap();
        assert_eq!(reopened.paper, Paper::A4);
        assert_eq!(reopened.title_page.title, "The lab\nPart two");
        assert_eq!(reopened.title_page.author, "Alex");
        let title = reopened.title_page.format(TitleField::Title);
        assert_eq!(title.alignment, TitleAlignment::Right);
        assert!(title.uppercase && title.strikethrough);
        assert_eq!(reopened.header_footer, original.header_footer);
        assert_eq!(reopened.header_footer.header, "\tDRAFT {{Page}}.");
        assert_eq!(reopened.header_footer.footer, "Confidential");
        assert_eq!(reopened.header_footer.starting_page, 7);
        assert_eq!(reopened.locked_pages[0].label, "7");
        assert_eq!(
            reopened.locked_pages[0].paragraph,
            reopened.paragraphs[0].id
        );
        assert!(reopened.paragraphs[0].omitted);
        assert_eq!(
            reopened.paragraphs[0]
                .format_override
                .as_ref()
                .unwrap()
                .starts_new_page,
            Some(true)
        );
        assert!(reopened.show_scene_numbers && !reopened.scene_numbers_locked);
        assert!(
            reopened.scene_number_settings.show_right && !reopened.scene_number_settings.show_left
        );
        assert_eq!(reopened.scene_number_settings.start, 9);
        let cue = &reopened.paragraphs[1];
        assert_eq!(cue.kind, Element::Dialogue);
        assert_eq!(cue.definition.as_deref(), Some("Stage Cue"));
        assert_eq!(cue.text, "𐐷é<b>literal</b>");
        assert!(cue.style_override && !cue.style.bold);
        assert_eq!(cue.format_override, original.paragraphs[1].format_override);
        assert_eq!(cue.color, Color(64, 160, 255));
        assert_eq!(cue.synopsis, "Line 1\nLine 2");
        let style = reopened.element_definition("Stage Cue").unwrap();
        assert_eq!(style, original.element_definition("Stage Cue").unwrap());
        assert_eq!(style.next_element, "Character");
        assert!(style.style.bold);
        let active = reopened.active_revision.unwrap();
        assert!(reopened.revision_settings.enabled);
        assert_eq!(
            cue.revision_ranges,
            [scrupulous_studio_doc::RevisionRange {
                start: 1,
                end: 2,
                revision: active
            }]
        );
        assert_eq!(
            cue.deletion_marks,
            [scrupulous_studio_doc::DeletionMark {
                offset: 1,
                revision: active
            }]
        );
        assert_eq!(reopened.paragraphs[2].kind, Element::PageBreak);
        assert_eq!(reopened.notes[0].text, "First line\nSecond line");
        assert!(reopened.notes[0].resolved);
        assert_eq!(
            reopened.writer_preferences.personal_dictionary,
            ["Échantillon"]
        );
    }

    #[test]
    fn legacy_osf_markup_and_dual_dialogue_survive_conversion() {
        let xml = r##"<document version="12"><info title="Legacy" author="Alex" title_format="&lt;i&gt;"/>
          <settings pagenumber_format="#." pagenumber_first="true"/>
          <paragraphs>
            <para><style basestylename="Character" dualdialogue="1"/><text>ALEX</text></para>
            <para><style basestylename="Dialogue"/><text>&lt;font="Courier"&gt;&lt;i&gt;Hi&lt;/i&gt;&lt;/font&gt; &lt;rev="3"&gt;there&lt;/rev&gt;.</text></para>
            <para><style basestylename="Character"/><text>JAMIE</text></para>
            <para><style basestylename="Dialogue"/><text>Hi.</text></para>
          </paragraphs></document>"##;
        let doc = crate::sniff_and_decode(xml.as_bytes(), None).unwrap();
        let reopened = read(&write(&doc).unwrap()).unwrap();
        assert_eq!(reopened.title_page.title, "Legacy");
        assert!(reopened.title_page.format(TitleField::Title).style.italic);
        assert!(reopened.header_footer.header_first_page);
        assert_eq!(reopened.paragraphs[1].text, "Hi there.");
        assert!(reopened.paragraphs[1].style.italic);
        let range = &reopened.paragraphs[1].revision_ranges[0];
        assert_eq!((range.start, range.end), (3, 8));
        assert!(!reopened.paragraphs[0].dual && reopened.paragraphs[2].dual);
    }

    #[test]
    fn package_reads_only_the_screenplay_and_reports_invalid_input() {
        let xml =
            b"<document><paragraphs><para><text>Screenplay.</text></para></paragraphs></document>";
        let attachment = vec![b'x'; MAX_FILE_BYTES + 1];
        let archive = zip::pack(&[
            ("other.xml", b"<metadata/>", true),
            ("media/attachment.xml", &attachment, true),
            ("SCRIPT/DOCUMENT.XML", xml, true),
        ])
        .unwrap();
        for document in [
            read(&archive).unwrap(),
            crate::sniff_and_decode(&archive, None).unwrap(),
        ] {
            assert_eq!(document.paragraphs[0].text, "Screenplay.");
        }
        let archive =
            zip::pack(&[("meta.xml", b"<meta/>", true), ("Script.OSF", xml, true)]).unwrap();
        assert_eq!(read(&archive).unwrap().paragraphs[0].text, "Screenplay.");
        let corrupt = zip::pack(&[("document.xml", b"<document><paragraphs>", true)]).unwrap();
        let error = crate::decode_format(crate::ImportFormat::FadeIn, &corrupt).unwrap_err();
        assert!(error.to_string().contains("Invalid Fade In document"));
    }

    #[test]
    fn explicit_export_can_exclude_a_populated_title_page() {
        let mut doc = Document {
            include_title_page: true,
            ..Document::default()
        };
        doc.title_page.title = "Private title".into();
        let mut options =
            crate::DocumentExportOptions::for_format(crate::ExportFormat::FadeIn, &doc);
        options.include_title_page = Some(false);
        let archive =
            crate::encode_format_with_options(crate::ExportFormat::FadeIn, &doc, &options).unwrap();
        let reopened = read(&archive).unwrap();
        assert!(!reopened.include_title_page);
        assert_ne!(reopened.title_page.title, doc.title_page.title);
    }

    #[test]
    fn hostile_fadein_xml_is_rejected() {
        for s in [
            "<!DOCTYPE x SYSTEM 'file:///etc/passwd'><document><paragraphs/></document>",
            "<document><paragraphs></document>",
            "<document><paragraphs><para><text>&unknown;</text></para></paragraphs></document>",
            "<document><paragraphs/></document><document><paragraphs/></document>",
        ] {
            assert!(read_xml(s).is_err(), "{s}");
        }
    }
}
