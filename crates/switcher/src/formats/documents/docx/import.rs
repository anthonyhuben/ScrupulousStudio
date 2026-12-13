//! Bounded Open XML parsing and screenplay reconstruction for DOCX files.
use super::*;
use quick_xml::{
    Reader, XmlVersion,
    events::{BytesStart, Event},
};
use scrupulous_studio_doc::{ParagraphFormatOverride, TextStyleRange, TitleFormat};
use std::collections::BTreeMap;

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
        suffix: level
            .child("suff")
            .and_then(|n| n.attr("val"))
            .unwrap_or("tab")
            .to_owned(),
    }
}

fn format_number(value: u32, format: &str) -> String {
    match format {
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
    ppr: Option<&XmlNode>,
    numbering: &WordNumbering,
    counters: &mut NumberingCounters,
) -> Option<String> {
    let number_props = ppr?.child("numPr")?;
    let num_id = number_props.child("numId")?.attr("val")?;
    if num_id == "0" {
        return None;
    }
    let level = number_props
        .child("ilvl")
        .and_then(|node| node.attr("val"))
        .and_then(|value| value.parse::<u8>().ok())
        .unwrap_or(0);
    let levels = numbering.get(num_id)?;
    let definition = levels.get(&level)?;
    if definition.text.is_empty() {
        return None;
    }
    counters.retain(|(active_num, active_level), _| active_num != num_id || *active_level <= level);
    let current = counters
        .entry((num_id.to_owned(), level))
        .or_insert(definition.start.saturating_sub(1));
    *current = current.saturating_add(1);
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
                rendered.push_str(&format_number(value, format));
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
    }
}

fn read_style_indent(properties: Option<&XmlNode>, style: &mut WordStyle) {
    if let Some(ppr) = properties {
        if let Some(ind) = ppr.child("ind") {
            style.left = ind
                .attr("left")
                .or_else(|| ind.attr("start"))
                .and_then(|v| v.parse().ok());
            style.right = ind
                .attr("right")
                .or_else(|| ind.attr("end"))
                .and_then(|v| v.parse().ok());
            style.first_indent = ind
                .attr("firstLine")
                .and_then(|value| value.parse::<i32>().ok())
                .or_else(|| {
                    ind.attr("hanging")
                        .and_then(|value| value.parse::<i32>().ok())
                        .map(|value| -value)
                });
        }
        if let Some(spacing) = ppr.child("spacing") {
            style.space_before = spacing.attr("before").and_then(|value| value.parse().ok());
            if let Some(line) = spacing
                .attr("line")
                .and_then(|value| value.parse::<u32>().ok())
                && spacing.attr("lineRule").is_none_or(|rule| rule == "auto")
            {
                style.spacing_hundredths =
                    Some(((line.saturating_mul(100) + 120) / 240).min(u16::MAX as u32) as u16);
            }
        }
        if let Some(page_break) = ppr.child("pageBreakBefore") {
            style.starts_new_page = Some(on(page_break));
        }
        style.align = ppr
            .child("jc")
            .and_then(|node| node.attr("val"))
            .map(str::to_owned);
    }
}

fn parse_styles(root: Option<&XmlNode>) -> BTreeMap<String, WordStyle> {
    let mut styles = BTreeMap::new();
    let Some(root) = root else { return styles };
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
    let mut result = WordStyle::default();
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
    }
    result
}

fn collect_run_text(
    node: &XmlNode,
    flags: RunFlags,
    styles: &BTreeMap<String, WordStyle>,
    text: &mut String,
    ranges: &mut Vec<TextStyleRange>,
    offset: &mut usize,
    page_break_after: &mut bool,
) {
    if matches!(
        node.name.as_str(),
        "del" | "moveFrom" | "instrText" | "fldChar"
    ) {
        return;
    }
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
        highlight: false,
    };
    let append =
        |text: &mut String, ranges: &mut Vec<TextStyleRange>, offset: &mut usize, value: &str| {
            let end = *offset + value.chars().count();
            TextStyleRange::push(ranges, *offset, end, style);
            text.push_str(value);
            *offset = end;
        };
    for child in &node.children {
        match child {
            XmlChild::Text(value) if node.name == "t" || node.name == "delText" => {
                append(text, ranges, offset, value);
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
                        append(text, ranges, offset, &code.to_string());
                    }
                }
                "br" if child.attr("type") == Some("page") => *page_break_after = true,
                "br" | "cr" => append(text, ranges, offset, "\n"),
                "lastRenderedPageBreak" => {}
                "fldChar" | "instrText" | "del" | "moveFrom" => {}
                "AlternateContent" => {
                    let branch = child
                        .children_named("Choice")
                        .next()
                        .or_else(|| child.children_named("Fallback").next());
                    if let Some(branch) = branch {
                        collect_run_text(
                            branch,
                            current,
                            styles,
                            text,
                            ranges,
                            offset,
                            page_break_after,
                        );
                    }
                }
                _ => collect_run_text(
                    child,
                    current,
                    styles,
                    text,
                    ranges,
                    offset,
                    page_break_after,
                ),
            },
            _ => {}
        }
    }
}

#[derive(Clone, Debug)]
struct ImportedParagraph {
    paragraph: Paragraph,
    centered: bool,
    alignment: TitleAlignment,
    page_break_before: bool,
    page_break_after: bool,
}

#[derive(Clone, Debug)]
enum Block {
    Paragraph(ImportedParagraph),
    Break,
}

fn into_blocks(item: ImportedParagraph) -> Vec<Block> {
    if item.paragraph.text.is_empty() {
        return (item.page_break_before || item.page_break_after)
            .then_some(Block::Break)
            .into_iter()
            .collect();
    }
    let mut blocks = Vec::with_capacity(3);
    if item.page_break_before {
        blocks.push(Block::Break);
    }
    blocks.push(Block::Paragraph(item.clone()));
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
    let list_prefix = numbering_prefix(ppr, numbering, numbering_counters);
    // Word stores paragraph indents relative to section margins, while the classifier uses
    // distances from the physical page edge; add margins before interpreting the geometry.
    base.left = Some(base.left.unwrap_or(0).saturating_add(page_margins.0));
    base.right = Some(base.right.unwrap_or(0).saturating_add(page_margins.1));
    let mut text = String::new();
    let mut run_styles = Vec::new();
    let mut offset = 0;
    let page_break_before = base.starts_new_page.unwrap_or(false);
    let mut page_break_after = ppr.and_then(|p| p.child("sectPr")).is_some_and(|section| {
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
                    },
                    styles,
                    &mut text,
                    &mut run_styles,
                    &mut offset,
                    &mut page_break_after,
                );
            }
        }
    }
    if let Some(prefix) = list_prefix {
        text.insert_str(0, &prefix);
        let shift = prefix.chars().count();
        for range in &mut run_styles {
            range.start += shift;
            range.end += shift;
        }
    }
    let start = text[..text.len() - text.trim_start().len()].chars().count();
    let text = text.trim();
    if text.is_empty() {
        return Ok(
            (page_break_before || page_break_after).then_some(ImportedParagraph {
                paragraph: Paragraph::default(),
                centered: false,
                alignment: TitleAlignment::Left,
                page_break_before,
                page_break_after,
            }),
        );
    }
    let left = base.left.unwrap_or(0);
    let right = base.right.unwrap_or(0);
    let align = base.align.as_deref().unwrap_or("");
    let (kind, uncertain) = classify(text, &base.name, left, right, align, previous);
    if uncertain {
        diagnostics.ambiguous_paragraphs += 1;
    }
    let source_range = start..start + text.chars().count();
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
            highlight: false,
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
    Ok(Some(ImportedParagraph {
        paragraph,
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
) -> Result<Vec<ImportedParagraph>> {
    let mut result = Vec::new();
    for child in &cell.children {
        if let XmlChild::Element(node) = child {
            if node.name == "p" {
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
            }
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
                )?);
                *previous = None;
            }
            _ => collect_body_blocks(
                node,
                styles,
                numbering,
                numbering_counters,
                diagnostics,
                previous,
                blocks,
                page_margins,
                page_width_twips,
            )?,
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

pub fn read(bytes: &[u8]) -> Result<Document> {
    Ok(read_with_diagnostics(bytes)?.document)
}

pub fn read_with_diagnostics(bytes: &[u8]) -> Result<DocxReadResult> {
    let paths = zip::list_entry_paths(bytes)?;
    let path_map: BTreeMap<String, String> = paths
        .into_iter()
        .map(|path| (path.to_ascii_lowercase(), path))
        .collect();
    let wanted = |path: &str| {
        path.eq_ignore_ascii_case("[Content_Types].xml")
            || path.to_ascii_lowercase().ends_with(".xml")
            || path.to_ascii_lowercase().ends_with(".rels")
    };
    // DOCX is a ZIP package with many binary assets. Inflate only XML and relationship parts,
    // which are enough to find the main story, style definitions, and linked headers/footers.
    let entries = zip::unpack_selected(bytes, MAX_DOCX_XML_TOTAL, MAX_DOCX_XML_PART, wanted)?;
    let parts: BTreeMap<String, Vec<u8>> = entries
        .into_iter()
        .map(|entry| (entry.path.to_ascii_lowercase(), entry.data))
        .collect();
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
    let document_bytes = parts
        .get(&doc_part.to_ascii_lowercase())
        .or_else(|| {
            path_map
                .get(&doc_part.to_ascii_lowercase())
                .and_then(|path| parts.get(&path.to_ascii_lowercase()))
        })
        .ok_or_else(|| invalid("missing main document part"))?;
    let document_root = parse_xml(&crate::decode_text(document_bytes))?;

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
    let mut blocks = Vec::new();
    let mut previous = None;
    let margins = page_margins(body);
    let page_width = page_width_twips(body);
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
    )?;
    let mut doc = Document::default();
    doc.paragraphs.clear();
    apply_page_size(&mut doc, body);
    apply_header_footer(
        &mut doc,
        body,
        document_relationships.as_ref(),
        &doc_part,
        &parts,
    );
    if let Some(prefix) = title_page_prefix(&blocks) {
        doc.title_page = scrupulous_studio_doc::TitlePage::default();
        import_title_page(&mut doc, &blocks, prefix.paragraph_count);
        blocks.drain(..prefix.blocks_consumed);
    }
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
                doc.paragraphs.push(imported.paragraph);
            }
        }
    }
    if diagnostics.ambiguous_paragraphs > 0 {
        diagnostics.warnings.push(format!("{} paragraph(s) had no recognized screenplay style and were classified using alignment, indents, text patterns, or sequence.", diagnostics.ambiguous_paragraphs));
    }
    if doc.paragraphs.is_empty() {
        let id = doc.allocate_id()?;
        doc.paragraphs.push(Paragraph::new(id, Element::Action, ""));
    }
    crate::text::classify_imported_screenplay(&mut doc);
    doc.validate()?;
    Ok(DocxReadResult {
        document: doc,
        diagnostics,
    })
}

pub fn read_xml(xml: &str) -> Result<Document> {
    parse_docx_xml(xml)
}

pub fn parse_docx_xml(xml: &str) -> Result<Document> {
    let root = parse_xml(xml)?;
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
    )?;
    let mut doc = Document::default();
    doc.paragraphs.clear();
    apply_page_size(&mut doc, body);
    for block in blocks {
        match block {
            Block::Break => {
                if !doc.paragraphs.is_empty() {
                    let id = doc.allocate_id()?;
                    doc.paragraphs
                        .push(Paragraph::new(id, Element::PageBreak, ""));
                }
            }
            Block::Paragraph(mut item) => {
                item.paragraph.id = doc.allocate_id()?;
                doc.paragraphs.push(item.paragraph);
            }
        }
    }
    if doc.paragraphs.is_empty() {
        let id = doc.allocate_id()?;
        doc.paragraphs.push(Paragraph::new(id, Element::Action, ""));
    }
    crate::text::classify_imported_screenplay(&mut doc);
    doc.validate()?;
    Ok(doc)
}
