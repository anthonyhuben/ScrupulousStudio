//! AbiWord's native AWML (`.abw`) document import and export adapter.
use crate::{Error, Result, decode_text, xml_escape};
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use scrupulous_studio_doc::{
    Document, Element, Paper, Paragraph, TextStyle, TitleAlignment, TitleField,
};
use std::collections::BTreeMap;

const AWML_NS: &str = "http://www.abisource.com/awml.dtd";
const SCRIPTCRAFT_NS: &str = "https://scriptcraft.app/ns/abiword";

#[derive(Clone, Debug)]
enum Child {
    Element(Node),
    Text(String),
}

#[derive(Clone, Debug)]
struct Node {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<Child>,
}

impl Node {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name || local_name(key) == name)
            .map(|(_, value)| value.as_str())
    }

    fn elements(&self) -> impl Iterator<Item = &Node> {
        self.children.iter().filter_map(|child| match child {
            Child::Element(node) => Some(node),
            Child::Text(_) => None,
        })
    }

    fn child(&self, name: &str) -> Option<&Node> {
        self.elements().find(|node| local_name(&node.name) == name)
    }

    fn text(&self) -> String {
        let mut output = String::new();
        append_text(self, &mut output, false);
        output
    }
}

fn local_name(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

fn invalid(message: impl std::fmt::Display) -> Error {
    Error::Invalid(format!("Invalid AbiWord document: {message}"))
}

fn start_node(event: &BytesStart<'_>) -> Result<Node> {
    let mut attrs = Vec::new();
    for attr in event.attributes() {
        let attr = attr.map_err(invalid)?;
        attrs.push((
            attr.key.as_ref().to_owned(),
            attr.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map_err(invalid)?
                .into_owned(),
        ));
    }
    Ok(Node {
        name: event.name().as_ref().to_owned(),
        attrs,
        children: Vec::new(),
    })
}

fn append_node(stack: &mut [Node], root: &mut Option<Node>, node: Node) -> Result<()> {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(Child::Element(node));
    } else if root.replace(node).is_some() {
        return Err(invalid("multiple root elements"));
    }
    Ok(())
}

fn parse_xml(xml: &str) -> Result<Node> {
    if xml.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
        return Err(invalid("file exceeds 16 MiB"));
    }
    let mut reader = Reader::from_str(xml.trim_start_matches('\u{feff}').trim_start());
    reader.config_mut().check_comments = true;
    let mut stack = Vec::new();
    let mut root = None;
    let mut count = 0usize;
    loop {
        match reader.read_event().map_err(invalid)? {
            Event::Start(event) => {
                count += 1;
                if stack.len() >= 64 || count > 500_000 {
                    return Err(invalid("XML structure limit exceeded"));
                }
                stack.push(start_node(&event)?);
            }
            Event::Empty(event) => {
                count += 1;
                if stack.len() >= 64 || count > 500_000 {
                    return Err(invalid("XML structure limit exceeded"));
                }
                append_node(&mut stack, &mut root, start_node(&event)?)?;
            }
            Event::End(event) => {
                let node = stack
                    .pop()
                    .ok_or_else(|| invalid("unexpected closing tag"))?;
                if node.name != event.name().as_ref() {
                    return Err(invalid("mismatched closing tag"));
                }
                append_node(&mut stack, &mut root, node)?;
            }
            Event::Text(event) => {
                let text = event
                    .xml_content(quick_xml::XmlVersion::Implicit1_0)
                    .into_owned();
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(Child::Text(text));
                } else if !text.trim().is_empty() {
                    return Err(invalid("text outside root"));
                }
            }
            Event::CData(event) => {
                let text = event
                    .xml_content(quick_xml::XmlVersion::Implicit1_0)
                    .into_owned();
                stack
                    .last_mut()
                    .ok_or_else(|| invalid("CDATA outside root"))?
                    .children
                    .push(Child::Text(text));
            }
            Event::GeneralRef(event) => {
                let name = event.as_ref();
                let text = if let Some(character) = event.resolve_char_ref().map_err(invalid)? {
                    character.to_string()
                } else {
                    quick_xml::escape::resolve_predefined_entity(&name)
                        .ok_or_else(|| invalid("unknown entity"))?
                        .into()
                };
                stack
                    .last_mut()
                    .ok_or_else(|| invalid("entity outside root"))?
                    .children
                    .push(Child::Text(text));
            }
            // AbiWord emits a public AWML DOCTYPE. It is only a format identifier here; external
            // subsets are never fetched and custom entities are rejected above.
            Event::DocType(_) | Event::Comment(_) | Event::PI(_) | Event::Decl(_) => {}
            Event::Eof => break,
        }
    }
    if !stack.is_empty() {
        return Err(invalid("incomplete document"));
    }
    let root = root.ok_or_else(|| invalid("missing root"))?;
    if local_name(&root.name) != "abiword" {
        return Err(invalid("expected an <abiword> root element"));
    }
    Ok(root)
}

fn append_text(node: &Node, output: &mut String, inline_only: bool) {
    for child in &node.children {
        match child {
            Child::Text(text) => output.push_str(text),
            Child::Element(child) => match local_name(&child.name) {
                "br" => output.push('\n'),
                "tab" => output.push('\t'),
                "pbr" | "image" | "data" => {}
                "field" if inline_only => append_text(child, output, inline_only),
                _ => append_text(child, output, inline_only),
            },
        }
    }
}

fn collect_styles(node: &Node, styles: &mut BTreeMap<String, String>) {
    if local_name(&node.name) == "s"
        && let (Some(name), Some(props)) = (node.attr("name"), node.attr("props"))
    {
        styles.insert(name.to_owned(), props.to_owned());
    }
    for child in node.elements() {
        collect_styles(child, styles);
    }
}

fn paragraph_kind(style_name: Option<&str>, custom: Option<&str>, props: &str) -> Element {
    if let Some(kind) = custom.and_then(parse_element_name) {
        return kind;
    }
    if let Some(kind) = style_name.and_then(parse_element_name) {
        return kind;
    }
    let alignment = property(props, "text-align").unwrap_or_default();
    if alignment.eq_ignore_ascii_case("right") {
        Element::Transition
    } else if alignment.eq_ignore_ascii_case("center") {
        Element::Centered
    } else {
        Element::Action
    }
}

fn parse_element_name(value: &str) -> Option<Element> {
    let normalized = value
        .trim()
        .to_ascii_lowercase()
        .replace([' ', '-', '_'], "");
    let normalized = normalized
        .strip_prefix("scrupulousstudio")
        .or_else(|| normalized.strip_prefix("scrupulous"))
        .or_else(|| normalized.strip_prefix("scriptcraft"))
        .unwrap_or(&normalized);
    Some(match normalized {
        "sceneheading" | "scene" | "slugline" => Element::SceneHeading,
        "action" | "description" => Element::Action,
        "character" => Element::Character,
        "dialogue" => Element::Dialogue,
        "parenthetical" => Element::Parenthetical,
        "transition" => Element::Transition,
        "shot" => Element::Shot,
        "general" | "normaltext" | "castlist" | "newact" | "endofact" => Element::General,
        "centered" | "center" => Element::Centered,
        "lyrics" | "lyric" => Element::Lyrics,
        "section" | "heading1" | "heading2" | "outline1" | "outline2" | "outline3" | "outline4" => {
            Element::Section
        }
        "synopsis" | "outlinebody" => Element::Synopsis,
        "pagebreak" => Element::PageBreak,
        _ => return None,
    })
}

fn text_style(props: &str) -> TextStyle {
    let weight = property(props, "font-weight").unwrap_or_default();
    let font_style = property(props, "font-style").unwrap_or_default();
    let decoration = property(props, "text-decoration").unwrap_or_default();
    TextStyle {
        bold: weight.eq_ignore_ascii_case("bold"),
        italic: font_style.eq_ignore_ascii_case("italic"),
        underline: decoration.to_ascii_lowercase().contains("underline"),
        strikethrough: decoration.to_ascii_lowercase().contains("line-through")
            || decoration.to_ascii_lowercase().contains("strikeout"),
        highlight: false,
    }
}

fn property<'a>(props: &'a str, name: &str) -> Option<&'a str> {
    props.split(';').find_map(|property| {
        let (key, value) = property.split_once(':')?;
        key.trim()
            .eq_ignore_ascii_case(name)
            .then_some(value.trim())
    })
}

fn merge_style(target: &mut TextStyle, value: TextStyle) {
    target.bold |= value.bold;
    target.italic |= value.italic;
    target.underline |= value.underline;
    target.strikethrough |= value.strikethrough;
}

fn inline_style(node: &Node, style: &mut TextStyle) {
    if local_name(&node.name) == "c" {
        merge_style(style, text_style(node.attr("props").unwrap_or_default()));
    }
    for child in node.elements() {
        inline_style(child, style);
    }
}

fn title_field(value: &str) -> Option<TitleField> {
    Some(
        match value.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "title" => TitleField::Title,
            "credit" => TitleField::Credit,
            "author" | "creator" => TitleField::Author,
            "source" | "subject" => TitleField::Source,
            "contact" => TitleField::Contact,
            "draft_date" | "date" => TitleField::DraftDate,
            _ => return None,
        },
    )
}

fn read_metadata(root: &Node, document: &mut Document) {
    let Some(metadata) = root.child("metadata") else {
        return;
    };
    for item in metadata
        .elements()
        .filter(|node| local_name(&node.name) == "m")
    {
        let Some(key) = item.attr("key") else {
            continue;
        };
        let field = if key.eq_ignore_ascii_case("dc.title") {
            Some(TitleField::Title)
        } else if key.eq_ignore_ascii_case("dc.creator") || key.eq_ignore_ascii_case("dc.author") {
            Some(TitleField::Author)
        } else if key.eq_ignore_ascii_case("dc.subject") {
            Some(TitleField::Source)
        } else if key.eq_ignore_ascii_case("dc.date") {
            Some(TitleField::DraftDate)
        } else {
            None
        };
        if let Some(field) = field {
            let value = item.text().trim().to_owned();
            if !value.is_empty() {
                *document.title_page.text_mut(field) = value;
            }
        }
    }
}

fn parse_page_size(root: &Node, document: &mut Document) {
    let Some(page_size) = root.child("pagesize") else {
        return;
    };
    if let Some(page_type) = page_size.attr("pagetype") {
        document.paper = match page_type.to_ascii_lowercase().as_str() {
            "a4" => Paper::A4,
            "legal" => Paper::Legal,
            "a5" => Paper::A5,
            "b5" => Paper::B5,
            _ => document.paper,
        };
        if !matches!(page_type.to_ascii_lowercase().as_str(), "custom" | "user") {
            return;
        }
    }
    let units = page_size.attr("units").unwrap_or("in").to_ascii_lowercase();
    let parse = |name: &str| -> Option<f32> {
        let raw = page_size.attr(name)?.trim();
        let number = raw
            .trim_end_matches(|ch: char| ch.is_ascii_alphabetic())
            .parse::<f32>()
            .ok()?;
        let unit = if raw.chars().any(|ch| ch.is_ascii_alphabetic()) {
            raw.trim_start_matches(|ch: char| ch.is_ascii_digit() || ch == '.')
                .to_ascii_lowercase()
        } else {
            units.clone()
        };
        Some(match unit.as_str() {
            "in" | "inch" | "inches" => number * 72.0,
            "cm" => number * 72.0 / 2.54,
            "mm" => number * 72.0 / 25.4,
            "pt" | "pts" => number,
            _ => return None,
        })
    };
    if let (Some(width), Some(height)) = (parse("width"), parse("height")) {
        document.paper = Paper::from_points(width, height).unwrap_or(document.paper);
    }
}

fn append_paragraph(
    node: &Node,
    styles: &BTreeMap<String, String>,
    document: &mut Document,
) -> Result<()> {
    let style_name = node.attr("style");
    let style_props = style_name
        .and_then(|name| styles.get(name))
        .map(String::as_str)
        .unwrap_or_default();
    let props = format!("{};{}", style_props, node.attr("props").unwrap_or_default());
    let custom_kind = node.attr("element");
    let mut content = String::new();
    append_text(node, &mut content, true);
    let content = content.trim().to_owned();

    if let Some(field_name) = node.attr("field")
        && let Some(field) = title_field(field_name)
    {
        *document.title_page.text_mut(field) = content;
        let mut format = document.title_page.format(field);
        let alignment = property(&props, "text-align").unwrap_or_default();
        format.alignment = if alignment.eq_ignore_ascii_case("left") {
            TitleAlignment::Left
        } else if alignment.eq_ignore_ascii_case("right") {
            TitleAlignment::Right
        } else if alignment.eq_ignore_ascii_case("justify") {
            TitleAlignment::Justify
        } else {
            TitleAlignment::Center
        };
        let mut style = TextStyle::default();
        inline_style(node, &mut style);
        merge_style(&mut style, text_style(&props));
        format.style = style;
        format.strikethrough = style.strikethrough;
        format.uppercase = property(&props, "text-transform")
            .is_some_and(|value| value.eq_ignore_ascii_case("uppercase"));
        document.title_page.set_format(field, format);
        document.include_title_page = true;
        return Ok(());
    }

    let kind = paragraph_kind(style_name, custom_kind, &props);
    if kind == Element::PageBreak || contains_element(node, "pbr") {
        if !content.is_empty() {
            let id = document.allocate_id()?;
            let mut paragraph = Paragraph::new(id, kind, content);
            merge_style(&mut paragraph.style, text_style(&props));
            document.paragraphs.push(paragraph);
        }
        let id = document.allocate_id()?;
        document
            .paragraphs
            .push(Paragraph::new(id, Element::PageBreak, ""));
        return Ok(());
    }
    if content.is_empty() {
        return Ok(());
    }
    let id = document.allocate_id()?;
    let mut paragraph = Paragraph::new(id, kind, content);
    merge_style(&mut paragraph.style, text_style(&props));
    inline_style(node, &mut paragraph.style);
    document.paragraphs.push(paragraph);
    Ok(())
}

fn contains_element(node: &Node, name: &str) -> bool {
    node.elements()
        .any(|child| local_name(&child.name) == name || contains_element(child, name))
}

fn collect_paragraphs(
    node: &Node,
    styles: &BTreeMap<String, String>,
    document: &mut Document,
) -> Result<()> {
    for child in node.elements() {
        match local_name(&child.name) {
            "p" => append_paragraph(child, styles, document)?,
            "pbr" => {
                if document.include_title_page && document.paragraphs.is_empty() {
                    continue;
                }
                let id = document.allocate_id()?;
                document
                    .paragraphs
                    .push(Paragraph::new(id, Element::PageBreak, ""));
            }
            "table" | "cell" | "row" | "td" | "tr" | "section" | "textbox" => {
                collect_paragraphs(child, styles, document)?
            }
            _ => {}
        }
    }
    Ok(())
}

/// Read an AbiWord document from UTF-8, UTF-16, or legacy Windows-1252 XML bytes.
pub fn read_bytes(bytes: &[u8]) -> Result<Document> {
    read(&decode_text(bytes))
}

/// Read an AbiWord AWML document.
pub fn read(xml: &str) -> Result<Document> {
    let root = parse_xml(xml)?;
    let mut document = Document::default();
    document.paragraphs.clear();
    read_metadata(&root, &mut document);
    parse_page_size(&root, &mut document);
    // AbiWord paragraphs refer to named style definitions, so resolve those first and use
    // the style's custom Scrupulous element marker before falling back to geometry/text clues.
    let mut styles = BTreeMap::new();
    collect_styles(&root, &mut styles);
    for section in root
        .elements()
        .filter(|node| local_name(&node.name) == "section")
    {
        collect_paragraphs(section, &styles, &mut document)?;
    }
    if document.paragraphs.is_empty() {
        let id = document.allocate_id()?;
        document
            .paragraphs
            .push(Paragraph::new(id, Element::Action, ""));
    }
    document.validate()?;
    Ok(document)
}

fn element_style_name(element: Element) -> &'static str {
    match element {
        Element::SceneHeading => "Scrupulous Scene Heading",
        Element::Action => "Scrupulous Action",
        Element::Character => "Scrupulous Character",
        Element::Dialogue => "Scrupulous Dialogue",
        Element::Parenthetical => "Scrupulous Parenthetical",
        Element::Transition => "Scrupulous Transition",
        Element::Shot => "Scrupulous Shot",
        Element::General => "Scrupulous General",
        Element::Centered => "Scrupulous Centered",
        Element::Lyrics => "Scrupulous Lyrics",
        Element::Section => "Scrupulous Section",
        Element::Synopsis => "Scrupulous Synopsis",
        Element::PageBreak => "Normal",
    }
}

fn element_props(element: Element, novel: bool) -> &'static str {
    if novel {
        return match element {
            Element::SceneHeading => {
                "font-family:Times New Roman; font-size:14pt; margin-top:24pt; margin-bottom:12pt; margin-left:0in; margin-right:0in; text-indent:0in; text-align:center; font-weight:bold; keep-with-next:1"
            }
            Element::Action => {
                "font-family:Times New Roman; font-size:12pt; margin-top:0pt; margin-bottom:6pt; margin-left:0in; margin-right:0in; text-indent:0.25in; text-align:left; line-height:1.2"
            }
            Element::Character
            | Element::Dialogue
            | Element::Parenthetical
            | Element::Transition
            | Element::Shot
            | Element::General
            | Element::Centered
            | Element::Lyrics => {
                "font-family:Times New Roman; font-size:12pt; margin-top:0pt; margin-bottom:6pt; margin-left:0in; margin-right:0in; text-indent:0.25in; text-align:left; line-height:1.2"
            }
            Element::Section => {
                "font-family:Times New Roman; font-size:14pt; margin-top:20pt; margin-bottom:8pt; margin-left:0in; margin-right:0in; text-indent:0in; text-align:left; font-weight:bold; keep-with-next:1"
            }
            Element::Synopsis => {
                "font-family:Times New Roman; font-size:12pt; margin-top:0pt; margin-bottom:6pt; margin-left:0in; margin-right:0in; text-indent:0.25in; text-align:left; font-style:italic; line-height:1.2"
            }
            Element::PageBreak => {
                "font-family:Times New Roman; font-size:12pt; margin-left:0in; margin-right:0in; text-indent:0in; text-align:left"
            }
        };
    }
    match element {
        Element::SceneHeading => {
            "font-family:Courier New; font-size:12pt; margin-left:0in; margin-right:0in; text-indent:0in; text-align:left; keep-with-next:1"
        }
        Element::Action => {
            "font-family:Courier New; font-size:12pt; margin-left:0in; margin-right:0in; text-indent:0in; text-align:left"
        }
        Element::Character => {
            "font-family:Courier New; font-size:12pt; margin-left:2.2in; margin-right:0in; text-indent:0in; text-align:left; keep-with-next:1"
        }
        Element::Dialogue => {
            "font-family:Courier New; font-size:12pt; margin-left:1in; margin-right:1.5in; text-indent:0in; text-align:left"
        }
        Element::Parenthetical => {
            "font-family:Courier New; font-size:12pt; margin-left:1.5in; margin-right:2in; text-indent:0in; text-align:left"
        }
        Element::Transition => {
            "font-family:Courier New; font-size:12pt; margin-left:0in; margin-right:0in; text-indent:0in; text-align:right"
        }
        Element::Shot => {
            "font-family:Courier New; font-size:12pt; margin-left:0in; margin-right:0in; text-indent:0in; text-align:left"
        }
        Element::General => {
            "font-family:Courier New; font-size:12pt; margin-left:0in; margin-right:0in; text-indent:0in; text-align:left"
        }
        Element::Centered => {
            "font-family:Courier New; font-size:12pt; margin-left:0in; margin-right:0in; text-indent:0in; text-align:center"
        }
        Element::Lyrics => {
            "font-family:Courier New; font-size:12pt; margin-left:0in; margin-right:0in; text-indent:0in; text-align:center"
        }
        Element::Section => {
            "font-family:Courier New; font-size:12pt; margin-left:0in; margin-right:0in; text-indent:0in; text-align:left; font-weight:bold; keep-with-next:1"
        }
        Element::Synopsis => {
            "font-family:Courier New; font-size:12pt; margin-left:0.5in; margin-right:0in; text-indent:0in; text-align:left; font-style:italic"
        }
        Element::PageBreak => {
            "font-family:Courier New; font-size:12pt; margin-left:0in; margin-right:0in; text-indent:0in; text-align:left"
        }
    }
}

fn text_props(style: TextStyle) -> String {
    let mut props = Vec::new();
    if style.bold {
        props.push("font-weight:bold");
    }
    if style.italic {
        props.push("font-style:italic");
    }
    let mut decorations = Vec::new();
    if style.underline {
        decorations.push("underline");
    }
    if style.strikethrough {
        decorations.push("line-through");
    }
    if !decorations.is_empty() {
        props.push("text-decoration:");
    }
    if props.is_empty() {
        String::new()
    } else {
        let mut output = props.join("; ");
        if !decorations.is_empty() {
            output.push_str(&decorations.join(" "));
        }
        output
    }
}

fn write_inline_text(text: &str, style: TextStyle, output: &mut String) {
    let props = text_props(style);
    output.push_str("<c");
    if !props.is_empty() {
        output.push_str(" props=\"");
        output.push_str(&xml_escape(&props));
        output.push('"');
    }
    output.push('>');
    for character in text.chars() {
        match character {
            '\n' => output.push_str("<br/>"),
            '\t' => output.push_str("<tab/>"),
            '\r' => {}
            _ => output.push_str(&xml_escape(&character.to_string())),
        }
    }
    output.push_str("</c>");
}

fn paper_dimensions(paper: Paper) -> (&'static str, f32, f32, &'static str) {
    match paper {
        Paper::Letter => ("Letter", 8.5, 11.0, "in"),
        Paper::A4 => ("A4", 210.0, 297.0, "mm"),
        Paper::Legal => ("Legal", 8.5, 14.0, "in"),
        Paper::A5 => ("A5", 148.0, 210.0, "mm"),
        Paper::B5 => ("B5", 176.0, 250.0, "mm"),
    }
}

fn field_metadata(field: TitleField) -> Option<&'static str> {
    match field {
        TitleField::Title => Some("dc.title"),
        TitleField::Author => Some("dc.creator"),
        TitleField::Source => Some("dc.subject"),
        TitleField::DraftDate => Some("dc.date"),
        TitleField::Credit | TitleField::Contact => None,
    }
}

fn format_alignment(alignment: TitleAlignment) -> &'static str {
    match alignment {
        TitleAlignment::Left => "left",
        TitleAlignment::Center => "center",
        TitleAlignment::Right => "right",
        TitleAlignment::Justify => "justify",
    }
}

fn write_title_field(
    document: &Document,
    field: TitleField,
    previous_position: Option<f32>,
    page_height: f32,
    output: &mut String,
) {
    let value = document.title_page.text(field);
    if value.trim().is_empty() {
        return;
    }
    let format = document.title_page.format(field);
    let mut style = format.style;
    style.strikethrough |= format.strikethrough;
    let margin_top = previous_position.map_or_else(
        || (field.position() * page_height - 72.0).max(0.0),
        |previous| (field.position() - previous) * page_height,
    );
    let mut props = format!(
        "text-align:{}; margin-top:{margin_top:.1}pt",
        format_alignment(format.alignment)
    );
    if format.uppercase {
        props.push_str("; text-transform:uppercase");
    }
    output.push_str("<p style=\"Normal\" sc:field=\"");
    output.push_str(field.name());
    output.push_str("\" props=\"");
    output.push_str(&xml_escape(&props));
    output.push_str("\">");
    write_inline_text(value, style, output);
    output.push_str("</p>\n");
}

/// Write AbiWord AWML. Screenplay element styles remain editable in AbiWord and the custom
/// namespaced marker makes their semantic types round-trip through Scrupulous.
pub fn write(document: &Document) -> Result<Vec<u8>> {
    document.validate()?;
    // Namespaced element markers preserve semantic roles in Scrupulous; the matching AWML
    // paragraph styles still make the screenplay's layout useful in other word processors.
    let (page_type, width, height, units) = paper_dimensions(document.paper);
    let novel = document.kind.is_long_form();
    let mut output = String::with_capacity(16_384);
    output.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    output.push_str("<!DOCTYPE abiword PUBLIC \"-//ABISOURCE//DTD AWML 1.0 Strict//EN\" \"http://www.abisource.com/awml.dtd\">\n");
    output.push_str("<abiword template=\"false\" styles=\"unlocked\" version=\"3.0.8\" xmlns=\"");
    output.push_str(AWML_NS);
    output.push_str("\" xmlns:sc=\"");
    output.push_str(SCRIPTCRAFT_NS);
    output.push_str(
        "\" fileformat=\"1.1\" xml:space=\"preserve\" props=\"dom-dir:ltr; lang:en-US\">\n",
    );
    output.push_str("<metadata><m key=\"dc.format\">application/x-abiword</m><m key=\"abiword.generator\">Scrupulous</m>");
    for field in TitleField::ALL {
        if let Some(key) = field_metadata(field) {
            let value = document.title_page.text(field);
            if !value.trim().is_empty() {
                output.push_str("<m key=\"");
                output.push_str(key);
                output.push_str("\">");
                output.push_str(&xml_escape(value));
                output.push_str("</m>");
            }
        }
    }
    output.push_str("</metadata>\n<styles>");
    let normal_style = if novel {
        "font-family:Times New Roman; font-size:12pt; font-weight:normal; font-style:normal; margin-top:0pt; margin-bottom:6pt; margin-left:0pt; margin-right:0pt; text-indent:0.25in; text-align:left; text-decoration:none; line-height:1.2; widows:2"
    } else {
        "font-family:Courier New; font-size:12pt; font-weight:normal; font-style:normal; margin-top:0pt; margin-bottom:0pt; margin-left:0pt; margin-right:0pt; text-indent:0in; text-align:left; text-decoration:none; widows:2"
    };
    output.push_str("<s type=\"P\" name=\"Normal\" followedby=\"Current Settings\" props=\"");
    output.push_str(normal_style);
    output.push_str("\"/>");
    for element in Element::EDITABLE
        .into_iter()
        .chain([Element::Section, Element::Synopsis])
    {
        let name = element_style_name(element);
        output.push_str("<s type=\"P\" name=\"");
        output.push_str(name);
        output.push_str("\" basedon=\"Normal\" followedby=\"Normal\" props=\"");
        output.push_str(element_props(element, novel));
        output.push_str("\"/>");
    }
    output.push_str("</styles>\n<pagesize pagetype=\"");
    output.push_str(page_type);
    output.push_str("\" orientation=\"portrait\" width=\"");
    output.push_str(&format!("{width:.3}"));
    output.push_str("\" height=\"");
    output.push_str(&format!("{height:.3}"));
    output.push_str("\" units=\"");
    output.push_str(units);
    let page_margins = if novel {
        "page-margin-left:1in; page-margin-right:1in; page-margin-top:1in; page-margin-bottom:1in"
    } else {
        "page-margin-left:1.5in; page-margin-right:1in; page-margin-top:1in; page-margin-bottom:1in"
    };
    output.push_str("\"/>\n<section props=\"");
    output.push_str(page_margins);
    output.push_str("\">\n");
    if document.include_title_page {
        let mut fields = TitleField::ALL.to_vec();
        fields.sort_by(|left, right| left.position().total_cmp(&right.position()));
        let mut previous_position = None;
        for field in fields {
            write_title_field(
                document,
                field,
                previous_position,
                document.paper.size().1,
                &mut output,
            );
            if !document.title_page.text(field).trim().is_empty() {
                previous_position = Some(field.position());
            }
        }
        output.push_str("<pbr/>\n");
    }
    let paragraphs = if document.include_title_page
        && document
            .paragraphs
            .first()
            .is_some_and(|paragraph| paragraph.kind == Element::PageBreak)
    {
        &document.paragraphs[1..]
    } else {
        &document.paragraphs
    };
    for (index, paragraph) in paragraphs.iter().enumerate() {
        if novel
            && index > 0
            && paragraph.definition.as_deref().is_some_and(|name| {
                matches!(name, "Chapter Title" | "Part Heading")
                    && document
                        .element_definitions
                        .iter()
                        .find(|definition| definition.name == name)
                        .is_some_and(|definition| definition.start_new_page)
            })
            && paragraphs[index - 1].kind != Element::PageBreak
        {
            output.push_str("<pbr/>\n");
        }
        let kind = paragraph.kind;
        output.push_str("<p style=\"");
        output.push_str(element_style_name(kind));
        output.push_str("\" sc:element=\"");
        output.push_str(kind.label().replace(' ', "").as_str());
        output.push_str("\">");
        if kind == Element::PageBreak {
            output.push_str("<pbr/>");
        } else {
            for (text, style) in crate::export_style_runs(document, paragraph, paragraph.style) {
                write_inline_text(&text, style, &mut output);
            }
        }
        output.push_str("</p>\n");
    }
    output.push_str("</section>\n</abiword>\n");
    if output.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
        return Err(Error::Invalid(
            "Serialized AbiWord document exceeds 16 MiB limit".into(),
        ));
    }
    Ok(output.into_bytes())
}
