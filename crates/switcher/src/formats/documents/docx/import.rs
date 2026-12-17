//! Bounded Open XML parsing and screenplay reconstruction for DOCX files.
use super::*;
use quick_xml::{
    Reader, XmlVersion,
    events::{BytesStart, Event},
};
use scrupulous_studio_doc::{ParagraphFormatOverride, TextStyleRange, TitleFormat};
use std::collections::BTreeMap;

mod chunks;
mod fields;
mod math;
mod symbols;

#[derive(Clone, Debug, Default)]
pub struct DocxReadDiagnostics {
    pub warnings: Vec<String>,
    pub ambiguous_paragraphs: usize,
}

#[derive(Clone, Debug)]
pub struct DocxReadResult {
    pub document: Document,
    pub diagnostics: DocxReadDiagnostics,
}

#[derive(Clone, Debug)]
enum XmlChild {
    Element(XmlNode),
    Text(String),
}

#[derive(Clone, Debug)]
struct XmlNode {
    name: String,
    attrs: BTreeMap<String, String>,
    children: Vec<XmlChild>,
}

impl XmlNode {
    fn new(name: String, attrs: BTreeMap<String, String>) -> Self {
        Self {
            name,
            attrs,
            children: Vec::new(),
        }
    }
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.get(name).map(String::as_str)
    }
    fn child(&self, name: &str) -> Option<&XmlNode> {
        self.children.iter().find_map(|child| match child {
            XmlChild::Element(node) if node.name == name => Some(node),
            _ => None,
        })
    }
    fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a XmlNode> + 'a {
        self.children.iter().filter_map(move |child| match child {
            XmlChild::Element(node) if node.name == name => Some(node),
            _ => None,
        })
    }
}

fn invalid(message: impl Into<String>) -> Error {
    Error::Invalid(format!("Invalid Word document: {}", message.into()))
}

fn local_name(name: &str) -> String {
    name.rsplit(':').next().unwrap_or(name).to_owned()
}

fn xml_start(event: &BytesStart<'_>) -> Result<XmlNode> {
    let name = local_name(event.name().as_ref());
    let mut attrs = BTreeMap::new();
    for attr in event.attributes() {
        let attr = attr.map_err(|error| invalid(error.to_string()))?;
        let key = local_name(attr.key.as_ref());
        let value = attr
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(|error| invalid(error.to_string()))?
            .into_owned();
        attrs.insert(key, value);
    }
    Ok(XmlNode::new(name, attrs))
}

fn attach_node(stack: &mut [XmlNode], root: &mut Option<XmlNode>, node: XmlNode) -> Result<()> {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(XmlChild::Element(node));
    } else if root.replace(node).is_some() {
        return Err(invalid("multiple root elements"));
    }
    Ok(())
}

fn parse_xml(xml: &str) -> Result<XmlNode> {
    if xml.len() > MAX_DOCX_XML_PART {
        return Err(invalid("XML part exceeds 16 MiB"));
    }
    let mut reader = Reader::from_str(xml.trim_start_matches('\u{feff}'));
    reader.config_mut().check_comments = true;
    let mut stack = Vec::new();
    let mut root = None;
    let mut count = 0usize;
    loop {
        match reader
            .read_event()
            .map_err(|error| invalid(error.to_string()))?
        {
            Event::Start(event) => {
                count += 1;
                if count > MAX_XML_NODES || stack.len() >= MAX_XML_DEPTH {
                    return Err(invalid("XML structure limit exceeded"));
                }
                stack.push(xml_start(&event)?);
            }
            Event::Empty(event) => {
                count += 1;
                if count > MAX_XML_NODES || stack.len() >= MAX_XML_DEPTH {
                    return Err(invalid("XML structure limit exceeded"));
                }
                attach_node(&mut stack, &mut root, xml_start(&event)?)?;
            }
            Event::End(event) => {
                let node = stack
                    .pop()
                    .ok_or_else(|| invalid("unexpected closing tag"))?;
                if node.name != event.local_name().as_ref() {
                    return Err(invalid("mismatched closing tag"));
                }
                attach_node(&mut stack, &mut root, node)?;
            }
            Event::Text(event) => {
                let text = event.xml_content(XmlVersion::Implicit1_0).into_owned();
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(XmlChild::Text(text));
                } else if !text.trim().is_empty() {
                    return Err(invalid("text outside root"));
                }
            }
            Event::CData(event) => {
                let text = event.xml_content(XmlVersion::Implicit1_0).into_owned();
                stack
                    .last_mut()
                    .ok_or_else(|| invalid("CDATA outside root"))?
                    .children
                    .push(XmlChild::Text(text));
            }
            Event::GeneralRef(event) => {
                let name = event.as_ref();
                let text = if let Some(ch) = event
                    .resolve_char_ref()
                    .map_err(|error| invalid(error.to_string()))?
                {
                    ch.to_string()
                } else {
                    quick_xml::escape::resolve_predefined_entity(&name)
                        .ok_or_else(|| invalid("unknown entity"))?
                        .into()
                };
                stack
                    .last_mut()
                    .ok_or_else(|| invalid("entity outside root"))?
                    .children
                    .push(XmlChild::Text(text));
            }
            Event::DocType(_) => return Err(invalid("DTD and external entities are not allowed")),
            Event::Comment(_) | Event::PI(_) | Event::Decl(_) => {}
            Event::Eof => break,
        }
    }
    if !stack.is_empty() {
        return Err(invalid("incomplete XML document"));
    }
    root.ok_or_else(|| invalid("missing XML root"))
}

#[derive(Clone, Debug, Default)]
struct WordStyle {
    name: String,
    based_on: String,
    style_type: String,
    is_default: bool,
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strike: Option<bool>,
    highlight: Option<bool>,
    font: Option<symbols::Font>,
    num_id: Option<String>,
    num_level: Option<u8>,
    left: Option<u32>,
    right: Option<u32>,
    first_indent: Option<i32>,
    space_before: Option<u32>,
    spacing_hundredths: Option<u16>,
    starts_new_page: Option<bool>,
    align: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct NumberLevel {
    start: u32,
    format: String,
    text: String,
    suffix: String,
    restart: Option<u8>,
    legal: bool,
}

type WordNumbering = BTreeMap<String, BTreeMap<u8, NumberLevel>>;
type NumberingCounters = BTreeMap<(String, u8), u32>;

fn parse_numbering(root: Option<&XmlNode>) -> WordNumbering {
    let Some(root) = root else {
        return WordNumbering::new();
    };
    let mut abstract_levels = BTreeMap::<String, BTreeMap<u8, NumberLevel>>::new();
    for abstract_num in root.children_named("abstractNum") {
        let Some(abstract_id) = abstract_num.attr("abstractNumId") else {
            continue;
        };
        let mut levels = BTreeMap::new();
        for level in abstract_num.children_named("lvl") {
            let Some(index) = level.attr("ilvl").and_then(|v| v.parse::<u8>().ok()) else {
                continue;
            };
            levels.insert(index, parse_number_level(level));
        }
        abstract_levels.insert(abstract_id.to_owned(), levels);
    }
    let mut numbering = WordNumbering::new();
    for num in root.children_named("num") {
        let (Some(num_id), Some(abstract_id)) = (
            num.attr("numId"),
            num.child("abstractNumId").and_then(|node| node.attr("val")),
        ) else {
            continue;
        };
        let mut levels = abstract_levels
            .get(abstract_id)
            .cloned()
            .unwrap_or_default();
        for override_level in num.children_named("lvlOverride") {
            let Some(index) = override_level
                .attr("ilvl")
                .and_then(|v| v.parse::<u8>().ok())
            else {
                continue;
            };
            if let Some(level) = override_level.child("lvl") {
                levels.insert(index, parse_number_level(level));
            }
            if let Some(start) = override_level
                .child("startOverride")
                .and_then(|n| n.attr("val"))
                .and_then(|v| v.parse().ok())
                && let Some(level) = levels.get_mut(&index)
            {
                level.start = start;
            }
        }
        numbering.insert(num_id.to_owned(), levels);
    }
    numbering
}

fn parse_number_level(level: &XmlNode) -> NumberLevel {
    NumberLevel {
        start: level
            .child("start")
            .and_then(|n| n.attr("val"))
            .and_then(|v| v.parse().ok())
            .unwrap_or(1),
        format: level
            .child("numFmt")
            .and_then(|n| n.attr("val"))
            .unwrap_or("decimal")
            .to_owned(),
        text: level
            .child("lvlText")
            .and_then(|n| n.attr("val"))
            .unwrap_or("")
            .to_owned(),
        restart: level
            .child("lvlRestart")
            .and_then(|n| n.attr("val"))
            .and_then(|v| v.parse().ok()),
        legal: level.child("isLgl").is_some_and(on),
        suffix: level
            .child("suff")
            .and_then(|n| n.attr("val"))
            .unwrap_or("tab")
            .to_owned(),
    }
}

fn format_number(value: u32, format: &str) -> String {
    match format {
        "decimalZero" => format!("{value:02}"),
        "ordinal" => {
            let suffix = if (11..=13).contains(&(value % 100)) {
                "th"
            } else {
                match value % 10 {
                    1 => "st",
                    2 => "nd",
                    3 => "rd",
                    _ => "th",
                }
            };
            format!("{value}{suffix}")
        }
        "lowerLetter" | "upperLetter" => {
            let mut value = value.max(1);
            let mut chars = Vec::new();
            while value > 0 {
                value -= 1;
                chars.push((b'a' + (value % 26) as u8) as char);
                value /= 26;
            }
            if format == "upperLetter" {
                chars
                    .iter_mut()
                    .for_each(|ch| *ch = ch.to_ascii_uppercase());
            }
            chars.iter().rev().collect()
        }
        "lowerRoman" | "upperRoman" => {
            let mut remaining = value.min(3999);
            let mut output = String::new();
            for (number, glyph) in [
                (1000, "M"),
                (900, "CM"),
                (500, "D"),
                (400, "CD"),
                (100, "C"),
                (90, "XC"),
                (50, "L"),
                (40, "XL"),
                (10, "X"),
                (9, "IX"),
                (5, "V"),
                (4, "IV"),
                (1, "I"),
            ] {
                while remaining >= number {
                    output.push_str(glyph);
                    remaining -= number;
                }
            }
            if format == "lowerRoman" {
                output.to_ascii_lowercase()
            } else {
                output
            }
        }
        _ => value.to_string(),
    }
}

fn numbering_prefix(
    style: &WordStyle,
    numbering: &WordNumbering,
    counters: &mut NumberingCounters,
) -> Option<String> {
    let num_id = style.num_id.as_deref()?;
    if num_id == "0" {
        return None;
    }
    let level = style.num_level.unwrap_or(0);
    let levels = numbering.get(num_id)?;
    let definition = levels.get(&level)?;
    if definition.text.is_empty() {
        return None;
    }
    counters.retain(|(active_num, active_level), _| {
        if active_num != num_id || *active_level <= level {
            return true;
        }
        let restart = levels.get(active_level).and_then(|item| item.restart);
        // Zero explicitly means never restart. Otherwise the value is a
        // one-based level, with the preceding level as the default.
        let trigger = restart.unwrap_or(*active_level);
        trigger == 0 || level >= trigger
    });
    match counters.entry((num_id.to_owned(), level)) {
        std::collections::btree_map::Entry::Occupied(mut entry) => {
            let next = entry.get().saturating_add(1);
            entry.insert(next);
        }
        std::collections::btree_map::Entry::Vacant(entry) => {
            entry.insert(definition.start);
        }
    };
    let mut rendered = String::new();
    let chars: Vec<char> = definition.text.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '%' && index + 1 < chars.len() && chars[index + 1].is_ascii_digit() {
            let mut end = index + 1;
            let mut referenced = 0u8;
            while end < chars.len() && chars[end].is_ascii_digit() {
                referenced = referenced
                    .saturating_mul(10)
                    .saturating_add(chars[end].to_digit(10).unwrap_or(0) as u8);
                end += 1;
            }
            if referenced > 0 {
                let referenced_level = referenced - 1;
                let value = counters
                    .get(&(num_id.to_owned(), referenced_level))
                    .copied()
                    .unwrap_or_else(|| {
                        levels
                            .get(&referenced_level)
                            .map(|item| item.start)
                            .unwrap_or(1)
                    });
                let format = levels
                    .get(&referenced_level)
                    .map(|item| item.format.as_str())
                    .unwrap_or("decimal");
                rendered.push_str(&format_number(
                    value,
                    if definition.legal { "decimal" } else { format },
                ));
                index = end;
                continue;
            }
        }
        rendered.push(chars[index]);
        index += 1;
    }
    rendered.push_str(match definition.suffix.as_str() {
        "space" => " ",
        "nothing" => "",
        _ => "\t",
    });
    Some(rendered)
}

fn on(node: &XmlNode) -> bool {
    node.attr("val").is_none_or(|value| {
        !matches!(
            value.to_ascii_lowercase().as_str(),
            "0" | "false" | "off" | "none"
        )
    })
}

fn symbol_font(properties: &XmlNode) -> Option<symbols::Font> {
    let fonts = properties.child("rFonts")?;
    let name = fonts
        .attr("ascii")
        .or_else(|| fonts.attr("hAnsi"))
        .or_else(|| fonts.attr("eastAsia"))?;
    Some(symbols::Font::named(name))
}

fn read_flags(properties: Option<&XmlNode>, style: &mut WordStyle) {
    if let Some(props) = properties {
        for (name, slot) in [
            ("b", &mut style.bold),
            ("i", &mut style.italic),
            ("u", &mut style.underline),
            ("strike", &mut style.strike),
        ] {
            if let Some(node) = props.child(name) {
                *slot = Some(on(node));
            }
        }
        if let Some(font) = symbol_font(props) {
            style.font = Some(font);
        }
        if let Some(highlight) = props.child("highlight") {
            style.highlight = Some(on(highlight));
        }
    }
}

fn read_style_indent(properties: Option<&XmlNode>, style: &mut WordStyle) {
    if let Some(ppr) = properties {
        if let Some(num) = ppr.child("numPr") {
            if let Some(id) = num.child("numId").and_then(|n| n.attr("val")) {
                style.num_id = Some(id.to_owned());
            }
            if let Some(level) = num
                .child("ilvl")
                .and_then(|n| n.attr("val"))
                .and_then(|v| v.parse().ok())
            {
                style.num_level = Some(level);
            }
        }
        if let Some(ind) = ppr.child("ind") {
            if let Some(value) = ind
                .attr("left")
                .or_else(|| ind.attr("start"))
                .and_then(|v| v.parse().ok())
            {
                style.left = Some(value);
            }
            if let Some(value) = ind
                .attr("right")
                .or_else(|| ind.attr("end"))
                .and_then(|v| v.parse().ok())
            {
                style.right = Some(value);
            }
            if let Some(value) = ind
                .attr("firstLine")
                .and_then(|v| v.parse::<i32>().ok())
                .or_else(|| {
                    ind.attr("hanging")
                        .and_then(|v| v.parse::<i32>().ok())
                        .map(i32::saturating_neg)
                })
            {
                style.first_indent = Some(value);
            }
        }
        if let Some(spacing) = ppr.child("spacing") {
            if let Some(before) = spacing.attr("before").and_then(|v| v.parse().ok()) {
                style.space_before = Some(before);
            }
            if let Some(line) = spacing.attr("line").and_then(|v| v.parse::<u32>().ok())
                && spacing.attr("lineRule").is_none_or(|rule| rule == "auto")
            {
                style.spacing_hundredths = Some(
                    ((line.saturating_mul(100).saturating_add(120)) / 240).min(u16::MAX as u32)
                        as u16,
                );
            }
        }
        if let Some(page_break) = ppr.child("pageBreakBefore") {
            style.starts_new_page = Some(on(page_break));
        }
        if let Some(align) = ppr.child("jc").and_then(|n| n.attr("val")) {
            style.align = Some(align.to_owned());
        }
    }
}

fn parse_styles(root: Option<&XmlNode>) -> BTreeMap<String, WordStyle> {
    let mut styles = BTreeMap::new();
    let Some(root) = root else { return styles };
    if let Some(defaults) = root.child("docDefaults") {
        let mut style = WordStyle::default();
        read_flags(
            defaults.child("rPrDefault").and_then(|n| n.child("rPr")),
            &mut style,
        );
        read_style_indent(
            defaults.child("pPrDefault").and_then(|n| n.child("pPr")),
            &mut style,
        );
        styles.insert("\0defaults".into(), style);
    }
    for node in root.children_named("style") {
        let Some(id) = node.attr("styleId") else {
            continue;
        };
        let mut style = WordStyle {
            name: node
                .child("name")
                .and_then(|n| n.attr("val"))
                .unwrap_or(id)
                .to_owned(),
            based_on: node
                .child("basedOn")
                .and_then(|n| n.attr("val"))
                .unwrap_or("")
                .to_owned(),
            style_type: node.attr("type").unwrap_or("").to_owned(),
            is_default: node.attr("default").is_some_and(|value| on_value(value)),
            ..Default::default()
        };
        read_flags(node.child("rPr"), &mut style);
        read_style_indent(node.child("pPr"), &mut style);
        styles.insert(id.to_owned(), style);
    }
    styles
}

fn merged_style(styles: &BTreeMap<String, WordStyle>, id: &str) -> WordStyle {
    let mut chain = Vec::new();
    let mut next = id;
    let mut seen = std::collections::BTreeSet::new();
    while !next.is_empty() && seen.insert(next.to_owned()) && chain.len() < MAX_XML_DEPTH {
        let Some(style) = styles.get(next) else { break };
        chain.push(style);
        next = &style.based_on;
    }
    let mut result = styles.get("\0defaults").cloned().unwrap_or_default();
    for style in chain.into_iter().rev() {
        if !style.name.is_empty() {
            result.name.clone_from(&style.name);
        }
        if style.bold.is_some() {
            result.bold = style.bold;
        }
        if style.italic.is_some() {
            result.italic = style.italic;
        }
        if style.underline.is_some() {
            result.underline = style.underline;
        }
        if style.strike.is_some() {
            result.strike = style.strike;
        }
        if style.highlight.is_some() {
            result.highlight = style.highlight;
        }
        if style.font.is_some() {
            result.font = style.font;
        }
        if style.num_id.is_some() {
            result.num_id.clone_from(&style.num_id);
        }
        if style.num_level.is_some() {
            result.num_level = style.num_level;
        }
        if style.left.is_some() {
            result.left = style.left;
        }
        if style.right.is_some() {
            result.right = style.right;
        }
        if style.first_indent.is_some() {
            result.first_indent = style.first_indent;
        }
        if style.space_before.is_some() {
            result.space_before = style.space_before;
        }
        if style.spacing_hundredths.is_some() {
            result.spacing_hundredths = style.spacing_hundredths;
        }
        if style.starts_new_page.is_some() {
            result.starts_new_page = style.starts_new_page;
        }
        if style.align.is_some() {
            result.align.clone_from(&style.align);
        }
    }
    result
}

fn on_value(value: &str) -> bool {
    !matches!(
        value.to_ascii_lowercase().as_str(),
        "0" | "false" | "off" | "none"
    )
}

fn default_paragraph_style(styles: &BTreeMap<String, WordStyle>) -> &str {
    styles
        .iter()
        .find(|(_, style)| style.style_type == "paragraph" && style.is_default)
        .map(|(id, _)| id.as_str())
        .unwrap_or("")
}

fn paragraph_format_override(
    style: &WordStyle,
    page_width_twips: u32,
    page_margins: (u32, u32),
) -> Option<ParagraphFormatOverride> {
    let mut format = ParagraphFormatOverride::default();
    if let Some(alignment) = style.align.as_deref() {
        format.alignment = match alignment {
            "left" | "start" => Some(TitleAlignment::Left),
            "center" => Some(TitleAlignment::Center),
            "right" | "end" => Some(TitleAlignment::Right),
            "both" | "distribute" => Some(TitleAlignment::Justify),
            _ => None,
        };
    }
    let milli_inches = |twips: i64| -> i32 {
        ((twips * 1000 + if twips >= 0 { 720 } else { -720 }) / 1440)
            .clamp(i32::MIN as i64, i32::MAX as i64) as i32
    };
    if let Some(left) = style.left {
        format.left_indent_milli_inches =
            Some(milli_inches(page_margins.0.saturating_add(left) as i64));
    }
    if let Some(right) = style.right {
        let right_edge = page_width_twips.saturating_sub(page_margins.1.saturating_add(right));
        format.right_indent_milli_inches = Some(milli_inches(right_edge as i64));
    }
    if let Some(first) = style.first_indent {
        format.first_indent_milli_inches = Some(milli_inches(first as i64));
    }
    if let Some(before) = style.space_before {
        format.space_before_centi_points =
            Some(before.saturating_mul(5).min(i32::MAX as u32) as i32);
    }
    format.spacing_hundredths = style.spacing_hundredths;
    (format.alignment.is_some()
        || format.left_indent_milli_inches.is_some()
        || format.right_indent_milli_inches.is_some()
        || format.first_indent_milli_inches.is_some()
        || format.space_before_centi_points.is_some()
        || format.spacing_hundredths.is_some())
    .then_some(format)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct RunFlags {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    highlight: bool,
    font: symbols::Font,
}

fn run_flags(
    node: &XmlNode,
    inherited: RunFlags,
    styles: &BTreeMap<String, WordStyle>,
) -> RunFlags {
    let mut result = inherited;
    if let Some(rpr) = node.child("rPr") {
        if let Some(style_id) = rpr.child("rStyle").and_then(|style| style.attr("val")) {
            let style = merged_style(styles, style_id);
            result.bold = style.bold.unwrap_or(result.bold);
            result.italic = style.italic.unwrap_or(result.italic);
            result.underline = style.underline.unwrap_or(result.underline);
            result.strike = style.strike.unwrap_or(result.strike);
            result.highlight = style.highlight.unwrap_or(result.highlight);
            result.font = style.font.unwrap_or(result.font);
        }
        for (name, slot) in [
            ("b", &mut result.bold),
            ("i", &mut result.italic),
            ("u", &mut result.underline),
            ("strike", &mut result.strike),
        ] {
            if let Some(flag) = rpr.child(name) {
                *slot = on(flag);
            }
        }
        if let Some(font) = symbol_font(rpr) {
            result.font = font;
        }
        if let Some(highlight) = rpr.child("highlight") {
            result.highlight = on(highlight);
        }
    }
    result
}

#[derive(Clone, Debug)]
struct ImportedRevision {
    start: usize,
    end: usize,
    author: String,
    date: String,
    deleted: bool,
}

fn revision_mark(node: &XmlNode, start: usize, end: usize, deleted: bool) -> ImportedRevision {
    ImportedRevision {
        start,
        end,
        deleted,
        author: node.attr("author").unwrap_or("Word revision").to_owned(),
        date: node.attr("date").unwrap_or("").to_owned(),
    }
}

fn collect_run_text(
    node: &XmlNode,
    flags: RunFlags,
    styles: &BTreeMap<String, WordStyle>,
    text: &mut String,
    ranges: &mut Vec<TextStyleRange>,
    offset: &mut usize,
    revisions: &mut Vec<ImportedRevision>,
) {
    if matches!(node.name.as_str(), "del" | "moveFrom") {
        revisions.push(revision_mark(node, *offset, *offset, true));
        return;
    }
    if matches!(
        node.name.as_str(),
        "instrText" | "fldChar" | "txbxContent" | "pPr" | "rPr"
    ) {
        return;
    }
    let start = *offset;
    let current = if node.name == "r" {
        run_flags(node, flags, styles)
    } else {
        flags
    };
    let style = TextStyle {
        bold: current.bold,
        italic: current.italic,
        underline: current.underline,
        strikethrough: current.strike,
        highlight: current.highlight,
    };
    let append =
        |text: &mut String, ranges: &mut Vec<TextStyleRange>, offset: &mut usize, value: &str| {
            let end = *offset + value.chars().count();
            TextStyleRange::push(ranges, *offset, end, style);
            text.push_str(value);
            *offset = end;
        };
    if matches!(node.name.as_str(), "oMath" | "oMathPara") {
        let rendered = math::text(node);
        append(text, ranges, offset, &rendered);
        return;
    }
    for child in &node.children {
        match child {
            XmlChild::Text(value) if node.name == "t" || node.name == "delText" => {
                let decoded: String = value.chars().map(|ch| current.font.character(ch)).collect();
                append(text, ranges, offset, &decoded);
            }
            XmlChild::Element(child) => match child.name.as_str() {
                "tab" => append(text, ranges, offset, "\t"),
                "noBreakHyphen" => append(text, ranges, offset, "\u{2011}"),
                "softHyphen" => append(text, ranges, offset, "\u{00ad}"),
                "sym" => {
                    if let Some(code) = child
                        .attr("char")
                        .and_then(|value| u32::from_str_radix(value, 16).ok())
                        .and_then(char::from_u32)
                        .filter(|ch| !ch.is_control())
                    {
                        let font = child
                            .attr("font")
                            .map(symbols::Font::named)
                            .unwrap_or(current.font);
                        append(text, ranges, offset, &font.character(code).to_string());
                    }
                }
                "br" if child.attr("type") == Some("page") => {
                    append(text, ranges, offset, "\u{000c}")
                }
                "br" | "cr" => append(text, ranges, offset, "\n"),
                "lastRenderedPageBreak" => {}
                "fldChar" | "instrText" => {}
                "AlternateContent" => {
                    let branch = child
                        .children_named("Choice")
                        .next()
                        .or_else(|| child.children_named("Fallback").next());
                    if let Some(branch) = branch {
                        collect_run_text(branch, current, styles, text, ranges, offset, revisions);
                    }
                }
                _ => collect_run_text(child, current, styles, text, ranges, offset, revisions),
            },
            _ => {}
        }
    }
    if matches!(node.name.as_str(), "ins" | "moveTo") && start < *offset {
        revisions.push(revision_mark(node, start, *offset, false));
    }
}

#[derive(Clone, Debug)]
struct ImportedParagraph {
    paragraph: Paragraph,
    centered: bool,
    alignment: TitleAlignment,
    page_break_before: bool,
    page_break_after: bool,
    annotations: Vec<(String, String)>,
    style_name: String,
    explicit_kind: bool,
    revisions: Vec<ImportedRevision>,
}

#[derive(Clone, Debug)]
enum Block {
    Paragraph(ImportedParagraph),
    Break,
}

fn into_blocks(item: ImportedParagraph) -> Vec<Block> {
    let mut blocks = Vec::new();
    if item.paragraph.text.is_empty()
        && (!item.annotations.is_empty() || !item.revisions.is_empty())
    {
        if item.page_break_before {
            blocks.push(Block::Break);
        }
        blocks.push(Block::Paragraph(item.clone()));
        if item.page_break_after {
            blocks.push(Block::Break);
        }
        return blocks;
    }
    if item.page_break_before {
        blocks.push(Block::Break);
    }
    // A Word page break can occur between runs in the same paragraph. Keep its
    // position and clip formatting using Unicode scalar offsets.
    let mut offset = 0;
    for (index, part) in item.paragraph.text.split('\u{000c}').enumerate() {
        if index > 0 {
            blocks.push(Block::Break);
            offset += 1;
        }
        let trimmed = part.trim();
        let leading = part[..part.len() - part.trim_start().len()].chars().count();
        let start = offset + leading;
        let end = start + trimmed.chars().count();
        if !trimmed.is_empty() {
            let mut paragraph = item.paragraph.clone();
            paragraph.text = trimmed.to_owned();
            paragraph.style_ranges = paragraph
                .style_ranges
                .into_iter()
                .filter_map(|range| range.clipped(start..end, 0))
                .collect();
            let mut segment = item.clone();
            segment.paragraph = paragraph;
            segment.page_break_before = false;
            segment.page_break_after = false;
            segment.revisions = item
                .revisions
                .iter()
                .filter_map(|revision| {
                    if revision.deleted {
                        (revision.start >= start && revision.start <= end).then(|| {
                            ImportedRevision {
                                start: revision.start - start,
                                end: revision.start - start,
                                ..revision.clone()
                            }
                        })
                    } else {
                        let from = revision.start.max(start);
                        let to = revision.end.min(end);
                        (from < to).then(|| ImportedRevision {
                            start: from - start,
                            end: to - start,
                            ..revision.clone()
                        })
                    }
                })
                .collect();
            if index > 0 {
                segment.annotations.clear();
            }
            blocks.push(Block::Paragraph(segment));
        }
        offset += part.chars().count();
    }
    if item.page_break_after {
        blocks.push(Block::Break);
    }
    blocks
}

fn style_element(style_name: &str, text: &str) -> Option<Element> {
    let name = style_name
        .to_ascii_lowercase()
        .replace('_', " ")
        .replace('-', " ");
    let name = name.trim();
    if name.contains("scene heading") || name.contains("slugline") || name.contains("scene slug") {
        Some(Element::SceneHeading)
    } else if name.contains("parenthetical") || name.contains("paren") {
        Some(Element::Parenthetical)
    } else if name.contains("character")
        || name.contains("speaker cue")
        || name.contains("dialogue cue")
    {
        Some(Element::Character)
    } else if name.contains("dialogue")
        || name.contains("dialog ")
        || name == "dialog"
        || name.contains("speech")
    {
        Some(Element::Dialogue)
    } else if name.contains("transition") {
        Some(Element::Transition)
    } else if name.contains("centered") || name == "center" {
        Some(Element::Centered)
    } else if name.contains("lyrics") || name == "lyric" {
        Some(Element::Lyrics)
    } else if name.contains("shot") {
        Some(Element::Shot)
    } else if name.contains("general") {
        Some(Element::General)
    } else if name.contains("synopsis") {
        Some(Element::Synopsis)
    } else if name.contains("section") {
        Some(Element::Section)
    } else if name.contains("action") || name.contains("description") || name.contains("narrative")
    {
        Some(Element::Action)
    } else if matches!(name, "heading 1" | "heading1" | "heading 2" | "heading2")
        && super::is_scene_heading(text)
    {
        Some(Element::SceneHeading)
    } else {
        None
    }
}

// Custom paragraph styles often inherit a named screenplay style. Consult the
// entire chain before falling back to geometry and text.
fn inherited_element(
    styles: &BTreeMap<String, WordStyle>,
    id: &str,
    text: &str,
) -> Option<Element> {
    let mut current = id;
    let mut seen = std::collections::BTreeSet::new();
    while !current.is_empty() && seen.len() < MAX_XML_DEPTH && seen.insert(current.to_owned()) {
        let Some(style) = styles.get(current) else {
            return style_element(current, text);
        };
        if let Some(kind) =
            style_element(&style.name, text).or_else(|| style_element(current, text))
        {
            return Some(kind);
        }
        current = &style.based_on;
    }
    None
}

fn classify(
    text: &str,
    style_name: &str,
    left: u32,
    right: u32,
    align: &str,
    previous: Option<Element>,
) -> (Element, bool) {
    // Prefer explicit Word paragraph style names; geometry and text casing are heuristics
    // for documents styled as ordinary prose instead of with screenplay styles.
    if let Some(kind) = style_element(style_name, text) {
        return (kind, false);
    }
    if super::is_scene_heading(text) {
        return (Element::SceneHeading, false);
    }
    if align == "center" {
        return (Element::Centered, false);
    }
    // Compare physical page-edge positions. The existing screenplay geometry
    // thresholds were defined for Word's conventional one-inch margins.
    if align == "right" || left >= 6440 || super::is_transition(text) {
        return (Element::Transition, false);
    }
    if text.starts_with('(')
        && text.ends_with(')')
        && ((3940..=4840).contains(&left)
            || matches!(previous, Some(Element::Character | Element::Parenthetical)))
    {
        return (Element::Parenthetical, true);
    }
    if (4640..=6240).contains(&left) {
        return (Element::Character, true);
    }
    if (3140..=4040).contains(&left) || right >= 3140 && left >= 2840 {
        return (Element::Dialogue, true);
    }
    if (4040..=4840).contains(&left) {
        return (Element::Parenthetical, true);
    }
    if matches!(previous, Some(Element::Character | Element::Parenthetical)) {
        return (Element::Dialogue, true);
    }
    (Element::Action, true)
}

fn paragraph_annotations(node: &XmlNode, annotations: &mut Vec<(String, String)>) {
    for child in &node.children {
        let XmlChild::Element(element) = child else {
            continue;
        };
        let kind = match element.name.as_str() {
            "commentRangeStart" | "commentReference" => Some("comment"),
            "footnoteReference" => Some("footnote"),
            "endnoteReference" => Some("endnote"),
            "del" | "moveFrom" | "txbxContent" | "pPr" | "rPr" => continue,
            _ => None,
        };
        if let Some(kind) = kind {
            if let Some(id) = element.attr("id") {
                let key = (kind.to_owned(), id.to_owned());
                if !annotations.contains(&key) {
                    annotations.push(key);
                }
            }
        } else {
            paragraph_annotations(element, annotations);
        }
    }
}

fn parse_paragraph(
    node: &XmlNode,
    styles: &BTreeMap<String, WordStyle>,
    numbering: &WordNumbering,
    numbering_counters: &mut NumberingCounters,
    diagnostics: &mut DocxReadDiagnostics,
    previous: Option<Element>,
    page_margins: (u32, u32),
    page_width_twips: u32,
) -> Result<Option<ImportedParagraph>> {
    let ppr = node.child("pPr");
    let direct_style_id = ppr
        .and_then(|p| p.child("pStyle"))
        .and_then(|s| s.attr("val"))
        .unwrap_or_else(|| default_paragraph_style(styles));
    let mut base = merged_style(styles, direct_style_id);
    if base.name.is_empty() {
        base.name = direct_style_id.to_owned();
    }
    if let Some(ppr) = ppr {
        read_style_indent(Some(ppr), &mut base);
        read_flags(ppr.child("rPr"), &mut base);
    }
    let format_override = paragraph_format_override(&base, page_width_twips, page_margins);
    let list_prefix = numbering_prefix(&base, numbering, numbering_counters);
    // Word stores paragraph indents relative to section margins, while the classifier uses
    // distances from the physical page edge; add margins before interpreting the geometry.
    base.left = Some(base.left.unwrap_or(0).saturating_add(page_margins.0));
    base.right = Some(base.right.unwrap_or(0).saturating_add(page_margins.1));
    let mut text = String::new();
    let mut run_styles = Vec::new();
    let mut offset = 0;
    let mut revisions = Vec::new();
    let page_break_before = base.starts_new_page.unwrap_or(false);
    let page_break_after = ppr.and_then(|p| p.child("sectPr")).is_some_and(|section| {
        section
            .child("type")
            .and_then(|kind| kind.attr("val"))
            .is_none_or(|kind| !matches!(kind, "continuous" | "nextColumn"))
    });
    for child in &node.children {
        if let XmlChild::Element(element) = child {
            if element.name != "pPr" {
                collect_run_text(
                    element,
                    RunFlags {
                        bold: base.bold.unwrap_or(false),
                        italic: base.italic.unwrap_or(false),
                        underline: base.underline.unwrap_or(false),
                        strike: base.strike.unwrap_or(false),
                        highlight: base.highlight.unwrap_or(false),
                        font: base.font.unwrap_or_default(),
                    },
                    styles,
                    &mut text,
                    &mut run_styles,
                    &mut offset,
                    &mut revisions,
                );
            }
        }
    }
    if let Some(prefix) = list_prefix {
        text.insert_str(0, &prefix);
        let shift = prefix.chars().count();
        for revision in &mut revisions {
            revision.start += shift;
            revision.end += shift;
        }
        for range in &mut run_styles {
            range.start += shift;
            range.end += shift;
        }
    }
    let trim_space = |ch: char| ch.is_whitespace() && ch != '\u{000c}';
    let trimmed_start = text.trim_start_matches(trim_space);
    let start = text[..text.len() - trimmed_start.len()].chars().count();
    let text = trimmed_start.trim_end_matches(trim_space);
    if text.is_empty() {
        let mut annotations = Vec::new();
        paragraph_annotations(node, &mut annotations);
        for revision in &mut revisions {
            revision.start = 0;
            revision.end = 0;
        }
        return Ok((page_break_before
            || page_break_after
            || !annotations.is_empty()
            || !revisions.is_empty())
        .then_some(ImportedParagraph {
            paragraph: Paragraph::default(),
            centered: false,
            alignment: TitleAlignment::Left,
            page_break_before,
            page_break_after,
            annotations,
            style_name: base.name.clone(),
            explicit_kind: false,
            revisions,
        }));
    }
    let left = base.left.unwrap_or(0);
    let right = base.right.unwrap_or(0);
    let align = base.align.as_deref().unwrap_or("");
    let semantic_kind = inherited_element(styles, direct_style_id, text)
        .or_else(|| style_element(&base.name, text));
    let (kind, uncertain) = semantic_kind
        .map(|kind| (kind, false))
        .unwrap_or_else(|| classify(text, &base.name, left, right, align, previous));
    if uncertain {
        diagnostics.ambiguous_paragraphs += 1;
    }
    let source_range = start..start + text.chars().count();
    let revisions = revisions
        .into_iter()
        .filter_map(|revision| {
            if revision.deleted {
                (revision.start >= source_range.start && revision.start <= source_range.end).then(
                    || ImportedRevision {
                        start: revision.start - source_range.start,
                        end: revision.start - source_range.start,
                        ..revision
                    },
                )
            } else {
                let from = revision.start.max(source_range.start);
                let to = revision.end.min(source_range.end);
                (from < to).then(|| ImportedRevision {
                    start: from - source_range.start,
                    end: to - source_range.start,
                    ..revision
                })
            }
        })
        .collect();
    let mut ranges = run_styles
        .into_iter()
        .filter_map(|range| range.clipped(source_range.clone(), 0))
        .collect::<Vec<_>>();
    let mut style = ranges.first().map_or(
        TextStyle {
            bold: base.bold.unwrap_or(false),
            italic: base.italic.unwrap_or(false),
            underline: base.underline.unwrap_or(false),
            strikethrough: base.strike.unwrap_or(false),
            highlight: base.highlight.unwrap_or(false),
        },
        |range| range.style,
    );
    let structural_bold = matches!(kind, Element::SceneHeading | Element::Shot);
    style.bold |= structural_bold;
    for range in &mut ranges {
        range.style.bold |= structural_bold;
    }
    ranges.retain(|range| range.style != style);
    let mut paragraph = Paragraph::new(0, kind, text);
    paragraph.style_override = style != paragraph.style || !ranges.is_empty();
    paragraph.style = style;
    paragraph.style_ranges = ranges;
    paragraph.format_override = format_override;
    let mut annotations = Vec::new();
    paragraph_annotations(node, &mut annotations);
    Ok(Some(ImportedParagraph {
        paragraph,
        annotations,
        style_name: base.name,
        explicit_kind: semantic_kind.is_some(),
        revisions,
        centered: align == "center",
        alignment: match align {
            "center" => TitleAlignment::Center,
            "right" => TitleAlignment::Right,
            "both" => TitleAlignment::Justify,
            _ => TitleAlignment::Left,
        },
        page_break_before,
        page_break_after,
    }))
}

fn parse_cell(
    cell: &XmlNode,
    styles: &BTreeMap<String, WordStyle>,
    numbering: &WordNumbering,
    numbering_counters: &mut NumberingCounters,
    diagnostics: &mut DocxReadDiagnostics,
    previous: &mut Option<Element>,
    page_margins: (u32, u32),
    page_width_twips: u32,
    chunks: &mut chunks::Imports<'_>,
) -> Result<Vec<ImportedParagraph>> {
    let mut result = Vec::new();
    for child in &cell.children {
        let XmlChild::Element(node) = child else {
            continue;
        };
        match node.name.as_str() {
            "p" => {
                if let Some(item) = parse_paragraph(
                    node,
                    styles,
                    numbering,
                    numbering_counters,
                    diagnostics,
                    *previous,
                    page_margins,
                    page_width_twips,
                )? {
                    *previous = if item.paragraph.text.is_empty() || item.page_break_after {
                        None
                    } else if item.paragraph.kind == Element::Dialogue {
                        Some(Element::Character)
                    } else {
                        Some(item.paragraph.kind)
                    };
                    result.push(item);
                } else {
                    *previous = None;
                }
                let mut boxes = Vec::new();
                text_boxes(node, &mut boxes);
                for content in boxes {
                    *previous = None;
                    result.extend(parse_cell(
                        content,
                        styles,
                        numbering,
                        numbering_counters,
                        diagnostics,
                        previous,
                        page_margins,
                        page_width_twips,
                        chunks,
                    )?);
                    *previous = None;
                }
            }
            "altChunk" => {
                for block in chunks.read(node.attr("id"), diagnostics) {
                    match block {
                        Block::Paragraph(item) => result.push(item),
                        Block::Break => result.push(ImportedParagraph {
                            paragraph: Paragraph::default(),
                            centered: false,
                            alignment: TitleAlignment::Left,
                            page_break_before: true,
                            page_break_after: false,
                            annotations: Vec::new(),
                            style_name: String::new(),
                            explicit_kind: false,
                            revisions: Vec::new(),
                        }),
                    }
                }
                *previous = None;
            }
            "tbl" => {
                // Nested tables are read in row order within their containing cell.
                for row in node.children_named("tr") {
                    for nested in row.children_named("tc") {
                        result.extend(parse_cell(
                            nested,
                            styles,
                            numbering,
                            numbering_counters,
                            diagnostics,
                            previous,
                            page_margins,
                            page_width_twips,
                            chunks,
                        )?);
                    }
                }
            }
            "sdt" => {
                if let Some(content) = node.child("sdtContent") {
                    result.extend(parse_cell(
                        content,
                        styles,
                        numbering,
                        numbering_counters,
                        diagnostics,
                        previous,
                        page_margins,
                        page_width_twips,
                        chunks,
                    )?);
                }
            }
            "customXml" | "ins" | "moveTo" | "sdtContent" => {
                result.extend(parse_cell(
                    node,
                    styles,
                    numbering,
                    numbering_counters,
                    diagnostics,
                    previous,
                    page_margins,
                    page_width_twips,
                    chunks,
                )?);
            }
            "AlternateContent" => {
                if let Some(branch) = node
                    .children_named("Choice")
                    .next()
                    .or_else(|| node.child("Fallback"))
                {
                    result.extend(parse_cell(
                        branch,
                        styles,
                        numbering,
                        numbering_counters,
                        diagnostics,
                        previous,
                        page_margins,
                        page_width_twips,
                        chunks,
                    )?);
                }
            }
            _ => {}
        }
    }
    Ok(result)
}

fn parse_table(
    table: &XmlNode,
    styles: &BTreeMap<String, WordStyle>,
    numbering: &WordNumbering,
    numbering_counters: &mut NumberingCounters,
    diagnostics: &mut DocxReadDiagnostics,
    page_margins: (u32, u32),
    page_width_twips: u32,
    chunks: &mut chunks::Imports<'_>,
) -> Result<Vec<Block>> {
    let mut columns: [Vec<ImportedParagraph>; 2] = [Vec::new(), Vec::new()];
    let mut column_previous = [None, None];
    let mut rows_in_order = Vec::new();
    let mut has_two_columns = true;
    for row in table.children_named("tr") {
        let cells: Vec<_> = row.children_named("tc").collect();
        has_two_columns &= cells.len() == 2;
        let mut row_content = Vec::new();
        for (index, cell) in cells.iter().enumerate() {
            let mut local_previous = None;
            let previous = if index < 2 {
                &mut column_previous[index]
            } else {
                &mut local_previous
            };
            let content = parse_cell(
                cell,
                styles,
                numbering,
                numbering_counters,
                diagnostics,
                previous,
                page_margins,
                page_width_twips,
                chunks,
            )?;
            if index < 2 {
                columns[index].extend(content.clone());
            }
            row_content.push(content);
        }
        rows_in_order.push(row_content);
    }
    let [left, mut right] = columns;
    if has_two_columns
        && left
            .first()
            .is_some_and(|p| p.paragraph.kind == Element::Character)
        && right
            .first()
            .is_some_and(|p| p.paragraph.kind == Element::Character)
    {
        right[0].paragraph.dual = true;
        Ok(left
            .into_iter()
            .chain(right)
            .flat_map(into_blocks)
            .collect())
    } else {
        diagnostics.warnings.push("A Word table was flattened row by row; two-column character/dialogue tables are preserved as dual dialogue.".into());
        Ok(rows_in_order
            .into_iter()
            .flatten()
            .flatten()
            .flat_map(into_blocks)
            .collect())
    }
}

// Text boxes live inside drawing runs but contain independent paragraphs. Import
// them once at the anchor position, keeping their text out of the host run.
fn text_boxes<'a>(node: &'a XmlNode, boxes: &mut Vec<&'a XmlNode>) {
    for child in &node.children {
        let XmlChild::Element(element) = child else {
            continue;
        };
        match element.name.as_str() {
            "txbxContent" => boxes.push(element),
            "del" | "moveFrom" => {}
            "AlternateContent" => {
                if let Some(branch) = element
                    .children_named("Choice")
                    .next()
                    .or_else(|| element.child("Fallback"))
                {
                    text_boxes(branch, boxes);
                }
            }
            _ => text_boxes(element, boxes),
        }
    }
}

fn collect_body_blocks(
    container: &XmlNode,
    styles: &BTreeMap<String, WordStyle>,
    numbering: &WordNumbering,
    numbering_counters: &mut NumberingCounters,
    diagnostics: &mut DocxReadDiagnostics,
    previous: &mut Option<Element>,
    blocks: &mut Vec<Block>,
    page_margins: (u32, u32),
    page_width_twips: u32,
    chunks: &mut chunks::Imports<'_>,
) -> Result<()> {
    for child in &container.children {
        let XmlChild::Element(node) = child else {
            continue;
        };
        match node.name.as_str() {
            "p" => {
                let starts_new_page = node
                    .child("pPr")
                    .and_then(|ppr| ppr.child("pageBreakBefore"))
                    .is_some_and(on);
                if starts_new_page {
                    *previous = None;
                }
                if let Some(item) = parse_paragraph(
                    node,
                    styles,
                    numbering,
                    numbering_counters,
                    diagnostics,
                    *previous,
                    page_margins,
                    page_width_twips,
                )? {
                    let page_break_after = item.page_break_after;
                    if !item.paragraph.text.is_empty() {
                        *previous = Some(item.paragraph.kind);
                    } else {
                        *previous = None;
                    }
                    blocks.extend(into_blocks(item));
                    if page_break_after {
                        *previous = None;
                    }
                } else {
                    *previous = None;
                }
                let mut boxes = Vec::new();
                text_boxes(node, &mut boxes);
                for content in boxes {
                    *previous = None;
                    collect_body_blocks(
                        content,
                        styles,
                        numbering,
                        numbering_counters,
                        diagnostics,
                        previous,
                        blocks,
                        page_margins,
                        page_width_twips,
                        chunks,
                    )?;
                    *previous = None;
                }
            }
            "altChunk" => {
                blocks.extend(chunks.read(node.attr("id"), diagnostics));
                *previous = None;
            }
            "tbl" => {
                blocks.extend(parse_table(
                    node,
                    styles,
                    numbering,
                    numbering_counters,
                    diagnostics,
                    page_margins,
                    page_width_twips,
                    chunks,
                )?);
                *previous = None;
            }
            "sdt" => {
                if let Some(content) = node.child("sdtContent") {
                    collect_body_blocks(
                        content,
                        styles,
                        numbering,
                        numbering_counters,
                        diagnostics,
                        previous,
                        blocks,
                        page_margins,
                        page_width_twips,
                        chunks,
                    )?;
                }
            }
            "AlternateContent" => {
                if let Some(branch) = node
                    .children_named("Choice")
                    .next()
                    .or_else(|| node.child("Fallback"))
                {
                    collect_body_blocks(
                        branch,
                        styles,
                        numbering,
                        numbering_counters,
                        diagnostics,
                        previous,
                        blocks,
                        page_margins,
                        page_width_twips,
                        chunks,
                    )?;
                }
            }
            "customXml" | "ins" | "moveTo" | "sdtContent" => collect_body_blocks(
                node,
                styles,
                numbering,
                numbering_counters,
                diagnostics,
                previous,
                blocks,
                page_margins,
                page_width_twips,
                chunks,
            )?,
            _ => {}
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct TitlePagePrefix {
    paragraph_count: usize,
    blocks_consumed: usize,
}

fn title_page_prefix(blocks: &[Block]) -> Option<TitlePagePrefix> {
    let explicit_break = blocks
        .iter()
        .position(|block| matches!(block, Block::Break));
    let paragraph_end = explicit_break.or_else(|| {
        blocks.iter().position(|block| {
            matches!(block, Block::Paragraph(p) if p.paragraph.kind == Element::SceneHeading)
        })
    })?;
    if paragraph_end == 0 || paragraph_end > 16 {
        return None;
    }
    let paragraphs: Vec<_> = blocks[..paragraph_end]
        .iter()
        .filter_map(|block| match block {
            Block::Paragraph(p) => Some(p),
            _ => None,
        })
        .collect();
    let centered = paragraphs.iter().filter(|p| p.centered).count();
    if centered >= 2
        && paragraphs
            .iter()
            .all(|p| p.centered || matches!(p.paragraph.kind, Element::Action | Element::General))
    {
        Some(TitlePagePrefix {
            paragraph_count: paragraph_end,
            blocks_consumed: paragraph_end + usize::from(explicit_break.is_some()),
        })
    } else {
        None
    }
}

fn set_title_field(
    doc: &mut Document,
    field: TitleField,
    text: &str,
    paragraph: &ImportedParagraph,
) {
    *doc.title_page.text_mut(field) = text.to_owned();
    let mut format = TitleFormat::for_field(field);
    format.style = paragraph.paragraph.style;
    format.alignment = paragraph.alignment;
    doc.title_page.set_format(field, format);
}

fn import_title_page(doc: &mut Document, blocks: &[Block], paragraph_count: usize) {
    let mut field = TitleField::Title;
    let mut have_title = false;
    let mut have_credit = false;
    let mut contacts = Vec::new();
    for block in &blocks[..paragraph_count] {
        let Block::Paragraph(item) = block else {
            continue;
        };
        let text = item.paragraph.text.trim();
        let lower = text.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "by" | "written by" | "screenplay by" | "story by" | "teleplay by"
        ) {
            set_title_field(doc, TitleField::Credit, text, item);
            field = TitleField::Author;
            have_credit = true;
        } else if lower.starts_with("based on")
            || lower.starts_with("from the")
            || lower.starts_with("adapted from")
        {
            set_title_field(doc, TitleField::Source, text, item);
            field = TitleField::Contact;
        } else if looks_like_draft_date(&lower) {
            set_title_field(doc, TitleField::DraftDate, text, item);
            field = TitleField::Contact;
        } else if !have_title {
            set_title_field(doc, TitleField::Title, text, item);
            have_title = true;
            field = TitleField::Author;
        } else if field == TitleField::Author && (have_credit || doc.title_page.author.is_empty()) {
            set_title_field(doc, TitleField::Author, text, item);
            field = TitleField::Source;
        } else {
            contacts.push(text.to_owned());
            field = TitleField::Contact;
        }
    }
    if !contacts.is_empty() {
        let mut value = String::new();
        for line in contacts {
            if !value.is_empty() {
                value.push('\n');
            }
            value.push_str(&line);
        }
        doc.title_page.contact = value;
    }
    doc.include_title_page = have_title;
}

fn looks_like_draft_date(text: &str) -> bool {
    if text.contains("draft") || text.contains("revision") || text.contains("date:") {
        return true;
    }
    if [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
        "jan.",
        "feb.",
        "mar.",
        "apr.",
        "jun.",
        "jul.",
        "aug.",
        "sep.",
        "oct.",
        "nov.",
        "dec.",
    ]
    .iter()
    .any(|month| text.contains(month))
    {
        return true;
    }
    let digits = text.chars().filter(char::is_ascii_digit).count();
    digits >= 6 && (text.contains('/') || text.contains('-')) && !text.contains('@')
}

fn apply_page_size(doc: &mut Document, body: &XmlNode) {
    if let Some(size) = body
        .child("sectPr")
        .and_then(|section| section.child("pgSz"))
    {
        let width = size
            .attr("w")
            .and_then(|value| value.parse::<f32>().ok())
            .map(|twips| twips / 20.0);
        let height = size
            .attr("h")
            .and_then(|value| value.parse::<f32>().ok())
            .map(|twips| twips / 20.0);
        if let (Some(width), Some(height)) = (width, height)
            && let Some(paper) = Paper::from_points(width, height)
        {
            doc.paper = paper;
        }
    }
}

fn page_margins(body: &XmlNode) -> (u32, u32) {
    let margins = body
        .child("sectPr")
        .and_then(|section| section.child("pgMar"));
    let read = |key: &str| {
        margins
            .and_then(|node| node.attr(key))
            .and_then(|value| value.parse::<u32>().ok())
            .unwrap_or(1440)
    };
    (read("left"), read("right"))
}

fn page_width_twips(body: &XmlNode) -> u32 {
    body.child("sectPr")
        .and_then(|section| section.child("pgSz"))
        .and_then(|size| size.attr("w"))
        .and_then(|width| width.parse::<u32>().ok())
        .unwrap_or(12_240)
}

fn relationship_target(root: &XmlNode, relationship_type_suffix: &str) -> Option<String> {
    root.children_named("Relationship").find_map(|rel| {
        let rel_type = rel.attr("Type")?;
        if !rel_type.ends_with(relationship_type_suffix)
            || rel.attr("TargetMode") == Some("External")
        {
            return None;
        }
        rel.attr("Target").map(str::to_owned)
    })
}

fn normalize_part(source: &str, target: &str) -> Option<String> {
    let base = if target.starts_with('/') {
        Vec::new()
    } else {
        source
            .split('/')
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .into_iter()
            .take(
                source
                    .split('/')
                    .filter(|part| !part.is_empty())
                    .count()
                    .saturating_sub(1),
            )
            .collect()
    };
    let mut parts: Vec<String> = base.into_iter().map(str::to_owned).collect();
    for part in target.trim_start_matches('/').split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            value => parts.push(value.to_owned()),
        }
    }
    Some(parts.join("/"))
}

fn rels_path(part: &str) -> String {
    if let Some((directory, file)) = part.rsplit_once('/') {
        format!("{directory}/_rels/{file}.rels")
    } else {
        format!("_rels/{part}.rels")
    }
}

fn relationship_target_by_id<'a>(root: &'a XmlNode, id: &str) -> Option<&'a str> {
    root.children_named("Relationship")
        .find(|rel| rel.attr("Id") == Some(id) && rel.attr("TargetMode") != Some("External"))
        .and_then(|rel| rel.attr("Target"))
}

fn descendant_text(node: &XmlNode) -> String {
    let mut text = String::new();
    for child in &node.children {
        match child {
            XmlChild::Text(value) => text.push_str(value),
            XmlChild::Element(element) => text.push_str(&descendant_text(element)),
        }
    }
    text
}

fn count_nodes_named(node: &XmlNode, names: &[&str]) -> usize {
    node.children
        .iter()
        .map(|child| match child {
            XmlChild::Element(element) => {
                usize::from(names.contains(&element.name.as_str()))
                    + count_nodes_named(element, names)
            }
            XmlChild::Text(_) => 0,
        })
        .sum()
}

fn report_unmapped_content(body: &XmlNode, diagnostics: &mut DocxReadDiagnostics) {
    let embedded_objects = count_nodes_named(body, &["object", "oleObject"]);
    if embedded_objects > 0 {
        diagnostics.warnings.push(format!(
            "{embedded_objects} embedded OLE object(s) could not be represented in the Scrupulous document and were skipped."
        ));
    }
}

fn is_page_field(instruction: &str) -> bool {
    instruction
        .split_whitespace()
        .next()
        .is_some_and(|command| command.eq_ignore_ascii_case("PAGE"))
}

fn collect_header_inline(
    node: &XmlNode,
    output: &mut String,
    field_instruction: &mut String,
    page_field_result: &mut bool,
) {
    match node.name.as_str() {
        "fldSimple" => {
            let instruction = node.attr("instr").unwrap_or("").trim();
            if is_page_field(instruction) {
                output.push_str("{{Page}}");
            } else {
                for child in &node.children {
                    if let XmlChild::Element(element) = child {
                        collect_header_inline(
                            element,
                            output,
                            field_instruction,
                            page_field_result,
                        );
                    }
                }
            }
            return;
        }
        "fldChar" => match node.attr("fldCharType") {
            Some("begin") => field_instruction.clear(),
            Some("separate") => {
                if is_page_field(field_instruction) {
                    output.push_str("{{Page}}");
                    *page_field_result = true;
                }
            }
            Some("end") => {
                *page_field_result = false;
                field_instruction.clear();
            }
            _ => {}
        },
        "instrText" => {
            field_instruction.push_str(&descendant_text(node));
            return;
        }
        "t" | "delText" => {
            if !*page_field_result {
                output.push_str(&descendant_text(node));
            }
            return;
        }
        "tab" => {
            output.push('\t');
            return;
        }
        "br" | "cr" => {
            output.push('\n');
            return;
        }
        _ => {}
    }
    for child in &node.children {
        if let XmlChild::Element(element) = child {
            collect_header_inline(element, output, field_instruction, page_field_result);
        }
    }
}

fn collect_header_paragraphs(node: &XmlNode, paragraphs: &mut Vec<String>) {
    if node.name == "p" {
        let mut text = String::new();
        let mut instruction = String::new();
        let mut page_field_result = false;
        collect_header_inline(node, &mut text, &mut instruction, &mut page_field_result);
        paragraphs.push(text);
        return;
    }
    for child in &node.children {
        if let XmlChild::Element(element) = child {
            collect_header_paragraphs(element, paragraphs);
        }
    }
}

fn referenced_header_text(
    section: &XmlNode,
    reference_type: &str,
    relationship_id: Option<&XmlNode>,
    document_part: &str,
    parts: &BTreeMap<String, Vec<u8>>,
) -> Option<String> {
    let reference = section
        .children_named(reference_type)
        .find(|reference| reference.attr("type").is_none_or(|kind| kind == "default"))?;
    let id = reference.attr("id")?;
    let target = relationship_target_by_id(relationship_id?, id)?;
    let path = normalize_part(document_part, target)?;
    let bytes = parts.get(&path.to_ascii_lowercase())?;
    let root = parse_xml(&crate::decode_text(bytes)).ok()?;
    let mut paragraphs = Vec::new();
    collect_header_paragraphs(&root, &mut paragraphs);
    Some(paragraphs.join("\n").trim().to_owned())
}

fn apply_header_footer(
    doc: &mut Document,
    body: &XmlNode,
    document_relationships: Option<&XmlNode>,
    document_part: &str,
    parts: &BTreeMap<String, Vec<u8>>,
) {
    let section = body.child("sectPr");
    let title_page = section.is_some_and(|section| section.child("titlePg").is_some());
    if let Some(section) = section {
        if let Some(start) = section
            .child("pgNumType")
            .and_then(|numbering| numbering.attr("start"))
            .and_then(|value| value.parse::<u32>().ok())
        {
            doc.header_footer.starting_page = start.max(1);
        }
        for (reference_name, first_reference_name, value, show, first_page) in [
            (
                "headerReference",
                "first",
                &mut doc.header_footer.header,
                &mut doc.header_footer.show_header,
                &mut doc.header_footer.header_first_page,
            ),
            (
                "footerReference",
                "first",
                &mut doc.header_footer.footer,
                &mut doc.header_footer.show_footer,
                &mut doc.header_footer.footer_first_page,
            ),
        ] {
            *show = false;
            let default_text = referenced_header_text(
                section,
                reference_name,
                document_relationships,
                document_part,
                parts,
            );
            if let Some(text) = default_text {
                *show = true;
                *value = text;
            }
            if title_page {
                let first = section
                    .children_named(reference_name)
                    .find(|reference| reference.attr("type") == Some(first_reference_name));
                let first_has_content = first.and_then(|reference| {
                    let id = reference.attr("id")?;
                    let target = relationship_target_by_id(document_relationships?, id)?;
                    let path = normalize_part(document_part, target)?;
                    let bytes = parts.get(&path.to_ascii_lowercase())?;
                    let root = parse_xml(&crate::decode_text(bytes)).ok()?;
                    let mut paragraphs = Vec::new();
                    collect_header_paragraphs(&root, &mut paragraphs);
                    Some(!paragraphs.join("\n").trim().is_empty())
                });
                *first_page = first_has_content.unwrap_or(false);
            } else {
                *first_page = true;
            }
        }
    }
}

type AnnotationTexts = BTreeMap<(String, String), String>;

fn annotation_text(node: &XmlNode, output: &mut String) {
    match node.name.as_str() {
        "del" | "moveFrom" | "pPr" | "rPr" | "instrText" => return,
        "t" => {
            output.push_str(&descendant_text(node));
            return;
        }
        "tab" => {
            output.push('\t');
            return;
        }
        "br" | "cr" => {
            output.push('\n');
            return;
        }
        _ => {}
    }
    for child in &node.children {
        if let XmlChild::Element(element) = child {
            annotation_text(element, output);
        }
    }
    if node.name == "p" && !output.ends_with('\n') {
        output.push('\n');
    }
}

// Notes and comments are separate package parts. Only follow internal
// relationships, and leave the main story usable if an optional part is bad.
fn read_annotations(
    relationships: Option<&XmlNode>,
    document_part: &str,
    parts: &BTreeMap<String, Vec<u8>>,
    diagnostics: &mut DocxReadDiagnostics,
) -> AnnotationTexts {
    let mut result = AnnotationTexts::new();
    let Some(relationships) = relationships else {
        return result;
    };
    for (suffix, kind) in [
        ("/comments", "comment"),
        ("/footnotes", "footnote"),
        ("/endnotes", "endnote"),
    ] {
        let Some(target) = relationship_target(relationships, suffix) else {
            continue;
        };
        let root = normalize_part(document_part, &target)
            .and_then(|path| parts.get(&path.to_ascii_lowercase()))
            .and_then(|bytes| parse_xml(&crate::decode_text(bytes)).ok());
        let Some(root) = root else {
            diagnostics
                .warnings
                .push(format!("The linked Word {kind} part could not be read."));
            continue;
        };
        for item in root.children_named(kind) {
            if item.attr("type").is_some_and(|value| value != "normal") {
                continue;
            }
            let Some(id) = item.attr("id") else { continue };
            let mut text = String::new();
            annotation_text(item, &mut text);
            let text = text.trim();
            if text.is_empty() {
                continue;
            }
            let label = if kind == "comment" {
                item.attr("author")
                    .filter(|author| !author.is_empty())
                    .map(|author| format!("Comment by {author}"))
                    .unwrap_or_else(|| "Comment".into())
            } else {
                format!(
                    "{} {id}",
                    if kind == "footnote" {
                        "Footnote"
                    } else {
                        "Endnote"
                    }
                )
            };
            result.insert((kind.to_owned(), id.to_owned()), format!("{label}: {text}"));
        }
    }
    result
}

fn heading_level(name: &str) -> Option<u8> {
    let compact: String = name
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '_' && *c != '-')
        .flat_map(char::to_lowercase)
        .collect();
    compact
        .strip_prefix("heading")?
        .parse::<u8>()
        .ok()
        .filter(|level| (1..=9).contains(level))
}

// Only select a prose workspace when the source supplies strong evidence.
// Ordinary screenplay documents often use generic Word headings as well.
fn source_kind(blocks: &[Block]) -> scrupulous_studio_doc::DocumentKind {
    use scrupulous_studio_doc::DocumentKind;
    let mut novel = false;
    let mut academic = false;
    let mut screenplay = false;
    for block in blocks {
        let Block::Paragraph(item) = block else {
            continue;
        };
        let name = item
            .style_name
            .to_ascii_lowercase()
            .replace(['_', '-'], " ");
        let text = item.paragraph.text.trim().to_ascii_lowercase();
        novel |= name.contains("chapter title")
            || name.contains("part heading")
            || (heading_level(&name).is_some()
                && (text.starts_with("chapter ") || text.starts_with("part ")));
        academic |= name.contains("works cited entry")
            || name.contains("works cited heading")
            || name.contains("paper title")
            || name.contains("bibliography entry");
        screenplay |= matches!(
            item.paragraph.kind,
            Element::Character | Element::Dialogue | Element::Parenthetical
        ) || super::is_scene_heading(&item.paragraph.text);
    }
    if screenplay {
        DocumentKind::Screenplay
    } else if academic {
        DocumentKind::AcademicWriting
    } else if novel {
        DocumentKind::Novel
    } else {
        DocumentKind::Screenplay
    }
}

fn apply_prose_style(item: &mut ImportedParagraph, doc: &Document) {
    let name = item.style_name.trim();
    let lower = name.to_ascii_lowercase().replace(['_', '-'], " ");
    let heading = heading_level(name);
    let definition = doc
        .element_definitions
        .iter()
        .find(|definition| definition.name.eq_ignore_ascii_case(&lower))
        .map(|definition| definition.name.clone())
        .or_else(|| {
            if doc.kind.is_novel() {
                if heading.is_some() || lower.contains("chapter title") {
                    Some("Chapter Title".into())
                } else if lower.contains("chapter subtitle") {
                    Some("Chapter Subtitle".into())
                } else {
                    Some("Body Text".into())
                }
            } else if heading.is_some() {
                Some("Body Text".into())
            } else {
                Some("Body Text".into())
            }
        });
    if let Some(name) = definition {
        if let Some(definition) = doc.element_definitions.iter().find(|d| d.name == name) {
            item.paragraph.kind = definition.kind();
        }
        item.paragraph.definition = Some(name);
    }
    item.paragraph.markup_heading_level = heading;
}

fn clear_default_headers(doc: &mut Document) {
    doc.header_footer = scrupulous_studio_doc::HeaderFooterSettings {
        header: String::new(),
        footer: String::new(),
        show_header: false,
        show_footer: false,
        ..Default::default()
    };
}

fn finish_document(
    doc: &mut Document,
    mut blocks: Vec<Block>,
    annotations: &AnnotationTexts,
    diagnostics: &mut DocxReadDiagnostics,
) -> Result<()> {
    doc.kind = source_kind(&blocks);
    if doc.kind.is_novel() {
        doc.element_definitions = scrupulous_studio_doc::novel_elements();
    } else if doc.kind.is_academic_writing() {
        doc.element_definitions = scrupulous_studio_doc::academic_elements();
    }
    if doc.kind.is_long_form() {
        for block in &mut blocks {
            if let Block::Paragraph(item) = block {
                apply_prose_style(item, doc);
            }
        }
    } else if let Some(prefix) = title_page_prefix(&blocks) {
        doc.title_page = scrupulous_studio_doc::TitlePage::default();
        import_title_page(doc, &blocks, prefix.paragraph_count);
        blocks.drain(..prefix.blocks_consumed);
    }
    let mut explicit = std::collections::BTreeSet::new();
    let mut revision_ids = BTreeMap::new();
    for block in blocks {
        match block {
            Block::Break => {
                if !doc.paragraphs.is_empty()
                    && doc
                        .paragraphs
                        .last()
                        .is_some_and(|p| p.kind != Element::PageBreak)
                {
                    let id = doc.allocate_id()?;
                    doc.paragraphs
                        .push(Paragraph::new(id, Element::PageBreak, ""));
                }
            }
            Block::Paragraph(mut imported) => {
                imported.paragraph.id = doc.allocate_id()?;
                let paragraph_id = imported.paragraph.id;
                for revision in imported.revisions {
                    let key = (revision.author.clone(), revision.date.clone());
                    let id = if let Some(id) = revision_ids.get(&key) {
                        *id
                    } else {
                        let id = doc.allocate_id()?;
                        doc.revisions.push(scrupulous_studio_doc::Revision {
                            id,
                            name: revision.author,
                            date: revision.date,
                            ..Default::default()
                        });
                        revision_ids.insert(key, id);
                        id
                    };
                    imported
                        .paragraph
                        .mark_range(revision.start, revision.end, Some(id));
                    // Imported changes remain visible while new edits stay untracked.
                    doc.active_revision.get_or_insert(id);
                    doc.revision_settings.display = scrupulous_studio_doc::RevisionDisplay::All;
                }
                if imported.explicit_kind {
                    explicit.insert(paragraph_id);
                }
                for key in imported.annotations {
                    if let Some(text) = annotations.get(&key) {
                        let id = doc.allocate_id()?;
                        doc.notes.push(scrupulous_studio_doc::Note {
                            id,
                            paragraph: paragraph_id,
                            text: text.clone(),
                            resolved: false,
                        });
                    }
                }
                doc.paragraphs.push(imported.paragraph);
            }
        }
    }
    if diagnostics.ambiguous_paragraphs > 0 && !doc.kind.is_long_form() {
        diagnostics.warnings.push(format!("{} paragraph(s) had no recognized screenplay style and were classified using alignment, indents, text patterns, or sequence.", diagnostics.ambiguous_paragraphs));
    }
    if doc.paragraphs.is_empty() {
        let id = doc.allocate_id()?;
        doc.paragraphs.push(Paragraph::new(id, Element::Action, ""));
    }
    crate::text::classify_imported_screenplay_preserving(doc, &explicit);
    Ok(())
}

pub fn read(bytes: &[u8]) -> Result<Document> {
    Ok(read_with_diagnostics(bytes)?.document)
}

pub fn read_with_diagnostics(bytes: &[u8]) -> Result<DocxReadResult> {
    // Validate the directory before reading any entries.
    zip::list_entry_paths(bytes)?;
    let wanted = |path: &str| {
        path.eq_ignore_ascii_case("[Content_Types].xml")
            || path.to_ascii_lowercase().ends_with(".xml")
            || path.to_ascii_lowercase().ends_with(".rels")
    };
    // DOCX is a ZIP package with many binary assets. Inflate only XML and relationship parts,
    // which are enough to find the main story, style definitions, and linked headers/footers.
    let entries = zip::unpack_selected(bytes, MAX_DOCX_XML_TOTAL, MAX_DOCX_XML_PART, wanted)?;
    let mut parts: BTreeMap<String, Vec<u8>> = entries
        .into_iter()
        .map(|entry| (entry.path.to_ascii_lowercase(), entry.data))
        .collect();
    // Read only the additional parts explicitly referenced by internal chunk relationships.
    let mut chunk_warning = None;
    let main = main_part(&parts)?;
    if let Some(rels) = parts.get(&rels_path(&main).to_ascii_lowercase()) {
        let rels = parse_xml(&crate::decode_text(rels))?;
        let targets: std::collections::BTreeSet<_> =
            chunks::targets(&rels, &main).into_iter().collect();
        if !targets.is_empty() {
            match zip::unpack_selected(bytes, MAX_DOCX_XML_TOTAL, chunks::MAX_CHUNK_BYTES, |path| {
                let key = path.trim_start_matches('/').to_ascii_lowercase();
                targets.contains(&key) && !parts.contains_key(&key)
            }) {
                Ok(extra) => {
                    for entry in extra {
                        parts.insert(
                            entry.path.trim_start_matches('/').to_ascii_lowercase(),
                            entry.data,
                        );
                    }
                }
                Err(_) => {
                    chunk_warning = Some(
                        "Alternative-format parts exceeded the import limits or could not be read."
                            .to_owned(),
                    )
                }
            }
        }
    }
    let mut result = read_parts(parts)?;
    if let Some(warning) = chunk_warning {
        result.diagnostics.warnings.push(warning);
    }
    Ok(result)
}

fn main_part(parts: &BTreeMap<String, Vec<u8>>) -> Result<String> {
    let mut doc_part = "word/document.xml".to_owned();
    if let Some(root_rels) = parts.get("_rels/.rels") {
        if let Some(target) = relationship_target(
            &parse_xml(&crate::decode_text(root_rels))?,
            "/officeDocument",
        ) {
            doc_part = normalize_part("", &target)
                .ok_or_else(|| invalid("invalid main document relationship target"))?;
        }
    }
    Ok(doc_part)
}

fn read_parts(parts: BTreeMap<String, Vec<u8>>) -> Result<DocxReadResult> {
    let doc_part = main_part(&parts)?;
    let document_bytes = parts
        .get(&doc_part.to_ascii_lowercase())
        .ok_or_else(|| invalid("missing main document part"))?;
    let mut document_root = parse_xml(&crate::decode_text(document_bytes))?;
    fields::prepare_story(&mut document_root);

    let mut diagnostics = DocxReadDiagnostics::default();
    let mut styles = BTreeMap::new();
    let rel_path = rels_path(&doc_part).to_ascii_lowercase();
    let document_relationships = parts
        .get(&rel_path)
        .map(|rels_bytes| parse_xml(&crate::decode_text(rels_bytes)))
        .transpose()?;
    if let Some(rels) = document_relationships.as_ref() {
        if let Some(target) = relationship_target(&rels, "/styles") {
            if let Some(path) = normalize_part(&doc_part, &target) {
                if let Some(xml) = parts.get(&path.to_ascii_lowercase()) {
                    styles = parse_styles(Some(&parse_xml(&crate::decode_text(xml))?));
                } else {
                    diagnostics.warnings.push("The linked Word styles part is missing; import used paragraph geometry and text patterns.".into());
                }
            }
        }
    }
    if styles.is_empty()
        && let Some(xml) = parts.get("word/styles.xml")
    {
        styles = parse_styles(Some(&parse_xml(&crate::decode_text(xml))?));
    }
    let mut numbering = WordNumbering::new();
    if let Some(rels) = document_relationships.as_ref() {
        if let Some(target) = relationship_target(rels, "/numbering") {
            if let Some(path) = normalize_part(&doc_part, &target) {
                if let Some(xml) = parts.get(&path.to_ascii_lowercase()) {
                    numbering = parse_numbering(Some(&parse_xml(&crate::decode_text(xml))?));
                } else {
                    diagnostics.warnings.push(
                        "The linked Word numbering part is missing; list labels may be incomplete."
                            .into(),
                    );
                }
            }
        }
    }
    if numbering.is_empty()
        && let Some(xml) = parts.get("word/numbering.xml")
    {
        numbering = parse_numbering(Some(&parse_xml(&crate::decode_text(xml))?));
    }
    let body = document_root
        .child("body")
        .ok_or_else(|| invalid("missing document body"))?;
    report_unmapped_content(body, &mut diagnostics);
    let annotations = read_annotations(
        document_relationships.as_ref(),
        &doc_part,
        &parts,
        &mut diagnostics,
    );
    let mut blocks = Vec::new();
    let mut previous = None;
    let margins = page_margins(body);
    let page_width = page_width_twips(body);
    let mut chunks = chunks::Imports::new(document_relationships.as_ref(), &doc_part, &parts);
    let mut numbering_counters = NumberingCounters::new();
    collect_body_blocks(
        body,
        &styles,
        &numbering,
        &mut numbering_counters,
        &mut diagnostics,
        &mut previous,
        &mut blocks,
        margins,
        page_width,
        &mut chunks,
    )?;
    let mut doc = Document::default();
    doc.paragraphs.clear();
    clear_default_headers(&mut doc);
    apply_page_size(&mut doc, body);
    apply_header_footer(
        &mut doc,
        body,
        document_relationships.as_ref(),
        &doc_part,
        &parts,
    );
    finish_document(&mut doc, blocks, &annotations, &mut diagnostics)?;
    doc.validate()?;
    Ok(DocxReadResult {
        document: doc,
        diagnostics,
    })
}

// Flat OPC stores each XML part inside a package element. Reuse the same
// relationship-aware importer as ZIP packages. Binary parts are intentionally
// skipped because the editor cannot represent inline images.
fn write_xml_node(node: &XmlNode, output: &mut String) {
    output.push('<');
    output.push_str(&node.name);
    for (key, value) in &node.attrs {
        output.push(' ');
        output.push_str(key);
        output.push_str("=\"");
        output.push_str(&xml_escape(value));
        output.push('"');
    }
    output.push('>');
    for child in &node.children {
        match child {
            XmlChild::Element(element) => write_xml_node(element, output),
            XmlChild::Text(text) => output.push_str(&xml_escape(text)),
        }
    }
    output.push_str("</");
    output.push_str(&node.name);
    output.push('>');
}

fn read_flat_package(root: &XmlNode) -> Result<DocxReadResult> {
    let mut parts = BTreeMap::new();
    let mut total = 0usize;
    for part in root.children_named("part") {
        let Some(name) = part.attr("name") else {
            continue;
        };
        let Some(path) = normalize_part("", name) else {
            return Err(invalid("invalid Flat OPC part name"));
        };
        let path = path.to_ascii_lowercase();
        if !(path.ends_with(".xml")
            || path.ends_with(".rels")
            || path.ends_with(".html")
            || path.ends_with(".xhtml"))
        {
            continue;
        }
        let Some(data) = part.child("xmlData") else {
            continue;
        };
        let mut content = String::new();
        for child in &data.children {
            if let XmlChild::Element(element) = child {
                write_xml_node(element, &mut content);
            }
        }
        if content.len() > MAX_DOCX_XML_PART {
            return Err(invalid("Flat OPC XML part exceeds 16 MiB"));
        }
        total = total
            .checked_add(content.len())
            .filter(|total| *total <= MAX_DOCX_XML_TOTAL)
            .ok_or_else(|| invalid("Flat OPC XML parts exceed 32 MiB"))?;
        if parts.insert(path, content.into_bytes()).is_some() {
            return Err(invalid("duplicate Flat OPC part"));
        }
    }
    read_parts(parts)
}

pub fn read_xml(xml: &str) -> Result<Document> {
    parse_docx_xml(xml)
}

pub fn parse_docx_xml(xml: &str) -> Result<Document> {
    let mut root = parse_xml(xml)?;
    if root.name == "package" {
        return Ok(read_flat_package(&root)?.document);
    }
    fields::prepare_story(&mut root);
    let body = root.child("body").unwrap_or(&root);
    let mut diagnostics = DocxReadDiagnostics::default();
    let mut blocks = Vec::new();
    let styles = BTreeMap::new();
    let numbering = WordNumbering::new();
    let mut previous = None;
    let margins = page_margins(body);
    let mut numbering_counters = NumberingCounters::new();
    collect_body_blocks(
        body,
        &styles,
        &numbering,
        &mut numbering_counters,
        &mut diagnostics,
        &mut previous,
        &mut blocks,
        margins,
        page_width_twips(body),
        &mut chunks::Imports::default(),
    )?;
    let mut doc = Document::default();
    doc.paragraphs.clear();
    clear_default_headers(&mut doc);
    apply_page_size(&mut doc, body);
    finish_document(&mut doc, blocks, &AnnotationTexts::new(), &mut diagnostics)?;
    doc.validate()?;
    Ok(doc)
}

#[cfg(test)]
mod tests;
