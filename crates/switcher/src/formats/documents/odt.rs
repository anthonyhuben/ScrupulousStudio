//! OpenDocument Text (.odt) document import and export adapter.
use crate::{
    Error, Result, decode_text,
    import_text::{ImportedText, set_styles},
    zip,
};
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use scrupulous_studio_doc::{
    Document, Element, Paragraph, TextStyle, TextStyleRange, TitleAlignment, TitleField, emphasis,
};

const MIME: &str = "application/vnd.oasis.opendocument.text";

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn mixed_odt_emphasis_survives_style_inheritance_and_round_trip() {
        let content = r#"<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0"
            xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"
            xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0"
            xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0">
          <office:automatic-styles>
            <style:style style:name="Action" style:family="paragraph"/>
            <style:style style:name="BoldAction" style:family="paragraph"><style:text-properties fo:font-weight="bold"/></style:style>
            <style:style style:name="Bold" style:family="text"><style:text-properties fo:font-weight="bold"/></style:style>
            <style:style style:name="Strong" style:family="text" style:parent-style-name="Bold"/>
            <style:style style:name="Italic" style:family="text"><style:text-properties fo:font-style="italic"/></style:style>
            <style:style style:name="Normal" style:family="text"><style:text-properties fo:font-weight="normal"/></style:style>
          </office:automatic-styles>
          <office:body><office:text>
            <text:p text:style-name="Action">Élise <text:span text:style-name="Strong">steps <text:span text:style-name="Italic">inside</text:span></text:span> and pauses.</text:p>
            <text:p text:style-name="BoldAction">Still <text:span text:style-name="Normal">here</text:span> now.</text:p>
          </office:text></office:body>
        </office:document-content>"#;
        let source = zip::pack(&[
            ("mimetype", MIME.as_bytes(), false),
            ("content.xml", content.as_bytes(), true),
        ])
        .unwrap();
        let format = crate::ImportFormat::OpenDocumentText;
        let imported = crate::decode_format(format, &source).unwrap();
        let reopened = crate::decode_format(format, &write(&imported).unwrap()).unwrap();
        for document in [&imported, &reopened] {
            assert_eq!(
                document.paragraphs[0].text,
                "Élise **steps *inside*** and pauses."
            );
            assert_eq!(document.paragraphs[1].text, "**Still** here **now.**");
        }
    }
}

fn invalid(message: impl std::fmt::Display) -> Error {
    Error::Invalid(format!("Invalid OpenDocument Text document: {message}"))
}

fn xml_escape(value: &str) -> String {
    crate::xml_escape(value)
}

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
    fn new(name: String, attrs: Vec<(String, String)>) -> Self {
        Self {
            name,
            attrs,
            children: Vec::new(),
        }
    }

    fn local_name(name: &str) -> &str {
        name.rsplit(':').next().unwrap_or(name)
    }

    fn attr(&self, local_name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(name, _)| Self::local_name(name) == local_name)
            .map(|(_, value)| value.as_str())
    }

    fn children_named(&self, local_name: &str) -> impl Iterator<Item = &Node> {
        self.children.iter().filter_map(move |child| match child {
            Child::Element(node) if Self::local_name(&node.name) == local_name => Some(node),
            _ => None,
        })
    }

    fn child(&self, local_name: &str) -> Option<&Node> {
        self.children_named(local_name).next()
    }
}

fn start_node(event: &BytesStart<'_>) -> Result<Node> {
    let name = event.name().as_ref().to_owned();
    let mut attrs = Vec::new();
    for attr in event.attributes() {
        let attr = attr.map_err(invalid)?;
        let key = attr.key.as_ref().to_owned();
        let value = attr
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(invalid)?
            .into_owned();
        attrs.push((key, value));
    }
    Ok(Node::new(name, attrs))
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
        return Err(invalid("XML part exceeds 16 MiB"));
    }
    let xml = xml.trim_start_matches('\u{feff}').trim_start();
    let mut reader = Reader::from_str(xml);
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
struct Style {
    name: String,
    family: String,
    parent: Option<String>,
    emphasis: EmphasisProperties,
    uppercase: bool,
    right: bool,
    center: bool,
    left_indent_twips: u32,
    page_break_before: bool,
    page_break_after: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct EmphasisProperties {
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strikethrough: Option<bool>,
}

impl EmphasisProperties {
    fn inherit(&mut self, parent: Self) {
        self.bold = self.bold.or(parent.bold);
        self.italic = self.italic.or(parent.italic);
        self.underline = self.underline.or(parent.underline);
        self.strikethrough = self.strikethrough.or(parent.strikethrough);
    }

    fn apply(self, base: TextStyle) -> TextStyle {
        TextStyle {
            bold: self.bold.unwrap_or(base.bold),
            italic: self.italic.unwrap_or(base.italic),
            underline: self.underline.unwrap_or(base.underline),
            strikethrough: self.strikethrough.unwrap_or(base.strikethrough),
            highlight: false,
        }
    }
}

impl Style {
    fn apply_emphasis(
        &self,
        styles: &std::collections::BTreeMap<String, Self>,
        base: TextStyle,
    ) -> TextStyle {
        let mut properties = self.emphasis;
        let mut parent = self.parent.as_deref();
        // The bound also limits work for malformed style cycles.
        for _ in 0..64 {
            let Some(style) = parent
                .and_then(|name| styles.get(name))
                .filter(|style| style.family == self.family)
            else {
                break;
            };
            properties.inherit(style.emphasis);
            parent = style.parent.as_deref();
        }
        properties.apply(base)
    }
}

fn parse_length_twips(value: &str) -> u32 {
    let value = value.trim();
    let split = value
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '+' || c == '-'))
        .unwrap_or(value.len());
    let number = value[..split].parse::<f32>().ok();
    let unit = value[split..].trim();
    let points = match (number, unit) {
        (Some(n), "in") => n * 72.0,
        (Some(n), "cm") => n / 2.54 * 72.0,
        (Some(n), "mm") => n / 25.4 * 72.0,
        (Some(n), "pt") => n,
        (Some(n), "pc") => n * 12.0,
        _ => 0.0,
    };
    (points.max(0.0) * 20.0).round() as u32
}

fn parse_style_node(node: &Node) -> Option<Style> {
    if Node::local_name(&node.name) != "style" {
        return None;
    }
    let name = node.attr("name")?.to_owned();
    let family = node.attr("family").unwrap_or_default().to_owned();
    let mut style = Style {
        name,
        family,
        parent: node.attr("parent-style-name").map(str::to_owned),
        ..Style::default()
    };
    for child in node.children.iter().filter_map(|c| match c {
        Child::Element(n) => Some(n),
        _ => None,
    }) {
        match Node::local_name(&child.name) {
            "paragraph-properties" => {
                style.left_indent_twips = child
                    .attr("margin-left")
                    .map(parse_length_twips)
                    .unwrap_or(0);
                let align = child.attr("text-align").unwrap_or_default();
                style.right = align == "end" || align == "right";
                style.center = align == "center";
                style.page_break_before = child.attr("break-before") == Some("page");
                style.page_break_after = child.attr("break-after") == Some("page");
            }
            "text-properties" => {
                style.emphasis = EmphasisProperties {
                    bold: child
                        .attr("font-weight")
                        .map(|v| v == "bold" || v.parse::<u16>().is_ok_and(|weight| weight >= 600)),
                    italic: child
                        .attr("font-style")
                        .map(|v| matches!(v, "italic" | "oblique")),
                    underline: child.attr("text-underline-style").map(|v| v != "none"),
                    strikethrough: child.attr("text-line-through-style").map(|v| v != "none"),
                };
                style.uppercase = child.attr("text-transform") == Some("uppercase");
            }
            _ => {}
        }
    }
    Some(style)
}

fn collect_styles(node: &Node, styles: &mut std::collections::BTreeMap<String, Style>) {
    if let Some(style) = parse_style_node(node) {
        styles.insert(style.name.clone(), style);
    }
    for child in node.children.iter().filter_map(|c| match c {
        Child::Element(n) => Some(n),
        _ => None,
    }) {
        collect_styles(child, styles);
    }
}

fn find_node<'a>(root: &'a Node, name: &str) -> Option<&'a Node> {
    if Node::local_name(&root.name) == name {
        return Some(root);
    }
    root.children.iter().find_map(|child| match child {
        Child::Element(node) => find_node(node, name),
        Child::Text(_) => None,
    })
}

fn node_text(node: &Node) -> String {
    let mut text = String::new();
    for child in &node.children {
        match child {
            Child::Text(value) => text.push_str(value),
            Child::Element(child) => text.push_str(&node_text(child)),
        }
    }
    text
}

fn append_text(
    node: &Node,
    styles: &std::collections::BTreeMap<String, Style>,
    inherited: TextStyle,
    text: &mut ImportedText,
) {
    match Node::local_name(&node.name) {
        "s" => {
            let count = node
                .attr("c")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(1)
                .clamp(1, 10_000);
            text.push(&" ".repeat(count), inherited);
        }
        "tab" => text.push("\t", inherited),
        "line-break" => text.push("\n", inherited),
        "soft-page-break" | "note" | "annotation" | "tracked-changes" | "deletion" => {}
        _ => {
            let current = node
                .attr("style-name")
                .and_then(|name| styles.get(name))
                .filter(|style| style.family == "text")
                .map_or(inherited, |style| style.apply_emphasis(styles, inherited));
            for child in &node.children {
                match child {
                    Child::Text(value) => text.push(value, current),
                    Child::Element(child) => append_text(child, styles, current, text),
                }
            }
        }
    }
}

fn map_style_kind(name: &str) -> Option<Element> {
    let normalized = name
        .trim()
        .to_ascii_lowercase()
        .replace("_20_", " ")
        .replace(['_', '-'], " ");
    let clean = normalized
        .strip_prefix("scrupulous studio")
        .or_else(|| normalized.strip_prefix("scrupulous"))
        .or_else(|| normalized.strip_prefix("scriptcraft"))
        .unwrap_or(&normalized)
        .trim_start();
    if clean.contains("scene")
        || clean.contains("slug")
        || clean == "heading 1"
        || clean == "heading 2"
    {
        Some(Element::SceneHeading)
    } else if clean.contains("character") || clean.contains("speaker") || clean.contains("cue") {
        Some(Element::Character)
    } else if clean.contains("parenthetical") || clean.contains("paren") {
        Some(Element::Parenthetical)
    } else if clean.contains("dialogue") || clean.contains("dialog") || clean.contains("speech") {
        Some(Element::Dialogue)
    } else if clean.contains("transition") {
        Some(Element::Transition)
    } else if clean.contains("shot") {
        Some(Element::Shot)
    } else if clean.contains("lyrics") || clean.contains("lyric") {
        Some(Element::Lyrics)
    } else if clean.contains("synopsis") || clean.contains("outline body") {
        Some(Element::Synopsis)
    } else if clean.contains("section") || clean.starts_with("outline ") {
        Some(Element::Section)
    } else if clean.contains("general") {
        Some(Element::General)
    } else if clean.contains("action")
        || clean.contains("description")
        || clean.contains("narrative")
        || clean == "text body"
    {
        Some(Element::Action)
    } else {
        None
    }
}

fn is_scene_heading(text: &str) -> bool {
    let upper = text.trim().to_ascii_uppercase();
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

fn is_transition(text: &str) -> bool {
    let upper = text.trim().to_ascii_uppercase();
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

fn paragraph_text(
    node: &Node,
    styles: &std::collections::BTreeMap<String, Style>,
) -> (String, Vec<TextStyleRange>) {
    let base = node
        .attr("style-name")
        .and_then(|name| styles.get(name))
        .filter(|style| style.family == "paragraph")
        .map_or(TextStyle::default(), |style| {
            style.apply_emphasis(styles, TextStyle::default())
        });
    let mut imported = ImportedText::default();
    append_text(node, styles, base, &mut imported);
    let text = imported.text.trim();
    let start = imported.text.len() - imported.text.trim_start().len();
    (
        text.to_owned(),
        imported.style_ranges(start..start + text.len()),
    )
}

fn collect_paragraphs<'a>(node: &'a Node, out: &mut Vec<&'a Node>) {
    match Node::local_name(&node.name) {
        "p" | "h" => out.push(node),
        "note" | "annotation" | "tracked-changes" | "deletion" => return,
        _ => {
            for child in node.children.iter().filter_map(|c| match c {
                Child::Element(n) => Some(n),
                _ => None,
            }) {
                collect_paragraphs(child, out);
            }
        }
    }
}

pub fn read(bytes: &[u8]) -> Result<Document> {
    // This adapter consumes only the mimetype, content, styles, and metadata parts.
    // Selecting those entries with an expanded-size budget would avoid inflating unused media.
    let entries = zip::unpack(bytes)?;
    let mime = zip::find_entry(&entries, "mimetype").map(|data| decode_text(data));
    if !mime.as_deref().is_some_and(|value| {
        matches!(
            value.trim(),
            MIME | "application/vnd.oasis.opendocument.text-template"
                | "application/vnd.oasis.opendocument.text-master"
        )
    }) {
        return Err(invalid("missing or unsupported ODT mimetype"));
    }
    let content =
        zip::find_entry(&entries, "content.xml").ok_or_else(|| invalid("missing content.xml"))?;
    let content = parse_xml(&decode_text(content))?;
    if Node::local_name(&content.name) != "document-content" {
        return Err(invalid(
            "content.xml is not an OpenDocument content document",
        ));
    }

    // OpenDocument styles can live in content.xml or styles.xml; collect both before reading
    // paragraphs because each text:p stores a style name rather than its full formatting.
    let mut styles = std::collections::BTreeMap::new();
    collect_styles(&content, &mut styles);
    if let Some(bytes) = zip::find_entry(&entries, "styles.xml") {
        let root = parse_xml(&decode_text(bytes))?;
        collect_styles(&root, &mut styles);
    }

    let body = find_node(&content, "body")
        .and_then(|n| n.child("text"))
        .ok_or_else(|| invalid("missing office:body/office:text"))?;
    let mut nodes = Vec::new();
    collect_paragraphs(body, &mut nodes);

    let mut doc = Document::default();
    doc.paragraphs.clear();
    if let Some(meta) = zip::find_entry(&entries, "meta.xml")
        && let Ok(meta) = parse_xml(&decode_text(meta))
    {
        if let Some(title) = find_node(&meta, "title").map(node_text) {
            if !title.trim().is_empty() {
                doc.title_page.title = title.trim().to_owned();
            }
        }
        if let Some(author) = find_node(&meta, "initial-creator")
            .or_else(|| find_node(&meta, "creator"))
            .map(node_text)
        {
            if !author.trim().is_empty() {
                doc.title_page.author = author.trim().to_owned();
            }
        }
    }
    let mut prev_was_character = false;
    let mut prev_was_parenthetical = false;
    let mut title_page_open = true;
    for node in nodes {
        let style_name = node.attr("style-name").unwrap_or_default();
        let Some(style) = styles.get(style_name) else {
            let (text, ranges) = paragraph_text(node, &styles);
            if text.is_empty() {
                continue;
            }
            let title_kind = style_name.to_ascii_lowercase();
            let title_field = if title_page_open
                && (title_kind.contains("title")
                    || title_kind.contains("credit")
                    || title_kind.contains("author")
                    || title_kind.contains("source")
                    || title_kind.contains("contact")
                    || title_kind.contains("draft"))
            {
                if title_kind.contains("credit") {
                    Some(TitleField::Credit)
                } else if title_kind.contains("author") {
                    Some(TitleField::Author)
                } else if title_kind.contains("source") {
                    Some(TitleField::Source)
                } else if title_kind.contains("contact") {
                    Some(TitleField::Contact)
                } else if title_kind.contains("draft") || title_kind.contains("date") {
                    Some(TitleField::DraftDate)
                } else {
                    Some(TitleField::Title)
                }
            } else {
                None
            };
            if let Some(field) = title_field {
                *doc.title_page.text_mut(field) = text;
                let mut format = doc.title_page.format(field);
                format.style = ranges
                    .iter()
                    .map(|range| range.style)
                    .fold(TextStyle::default(), emphasis::combine);
                if let Some(align) = style_name.to_ascii_lowercase().split("align ").nth(1) {
                    format.alignment = match align {
                        "left" => TitleAlignment::Left,
                        "right" => TitleAlignment::Right,
                        "justify" => TitleAlignment::Justify,
                        _ => TitleAlignment::Center,
                    };
                }
                doc.title_page.set_format(field, format);
                continue;
            }
            title_page_open = false;
            prev_was_character = false;
            prev_was_parenthetical = false;
            let id = doc.allocate_id()?;
            let mut paragraph = Paragraph::new(id, Element::Action, text);
            set_styles(&mut paragraph, ranges);
            doc.paragraphs.push(paragraph);
            continue;
        };
        let lower_name = style.name.to_ascii_lowercase();
        if lower_name.contains("pagebreak") {
            let id = doc.allocate_id()?;
            doc.paragraphs
                .push(Paragraph::new(id, Element::PageBreak, ""));
            title_page_open = false;
            continue;
        }
        let (text, ranges) = paragraph_text(node, &styles);
        if style.page_break_before {
            let id = doc.allocate_id()?;
            doc.paragraphs
                .push(Paragraph::new(id, Element::PageBreak, ""));
        }
        if title_page_open
            && [
                "title",
                "credit",
                "author",
                "source",
                "contact",
                "draft date",
            ]
            .iter()
            .any(|field| lower_name.contains(field))
        {
            let field = if lower_name.contains("credit") {
                TitleField::Credit
            } else if lower_name.contains("author") {
                TitleField::Author
            } else if lower_name.contains("source") {
                TitleField::Source
            } else if lower_name.contains("contact") {
                TitleField::Contact
            } else if lower_name.contains("draft") || lower_name.contains("date") {
                TitleField::DraftDate
            } else {
                TitleField::Title
            };
            *doc.title_page.text_mut(field) = text;
            let mut format = doc.title_page.format(field);
            let base = style.apply_emphasis(&styles, TextStyle::default());
            format.style = ranges
                .iter()
                .map(|range| range.style)
                .fold(base, emphasis::combine);
            format.strikethrough |= base.strikethrough;
            format.uppercase |= style.uppercase;
            format.alignment = if style.center {
                TitleAlignment::Center
            } else if style.right {
                TitleAlignment::Right
            } else {
                TitleAlignment::Left
            };
            doc.title_page.set_format(field, format);
            continue;
        }
        title_page_open = false;
        let kind = map_style_kind(&style.name)
            .or_else(|| {
                if is_scene_heading(&text) {
                    Some(Element::SceneHeading)
                } else if is_transition(&text) || style.right || style.left_indent_twips >= 4500 {
                    Some(Element::Transition)
                } else if text.starts_with('(')
                    && text.ends_with(')')
                    && (prev_was_character
                        || prev_was_parenthetical
                        || (1800..=3000).contains(&style.left_indent_twips))
                {
                    Some(Element::Parenthetical)
                } else if (2200..=5500).contains(&style.left_indent_twips) {
                    Some(Element::Character)
                } else if (900..2200).contains(&style.left_indent_twips)
                    || prev_was_character
                    || prev_was_parenthetical
                {
                    Some(Element::Dialogue)
                } else if style.center {
                    Some(Element::Centered)
                } else {
                    Some(Element::Action)
                }
            })
            .unwrap_or(Element::Action);
        match kind {
            Element::Character => {
                prev_was_character = true;
                prev_was_parenthetical = false;
            }
            Element::Parenthetical => prev_was_parenthetical = true,
            Element::Dialogue => {
                prev_was_character = false;
                prev_was_parenthetical = false;
            }
            _ => {
                prev_was_character = false;
                prev_was_parenthetical = false;
            }
        }
        let id = doc.allocate_id()?;
        let mut paragraph = Paragraph::new(id, kind, text);
        set_styles(&mut paragraph, ranges);
        doc.paragraphs.push(paragraph);
        if style.page_break_after {
            let id = doc.allocate_id()?;
            doc.paragraphs
                .push(Paragraph::new(id, Element::PageBreak, ""));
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

fn title_field_name(field: TitleField) -> &'static str {
    match field {
        TitleField::Title => "Title",
        TitleField::Credit => "Credit",
        TitleField::Author => "Author",
        TitleField::Source => "Source",
        TitleField::Contact => "Contact",
        TitleField::DraftDate => "DraftDate",
    }
}

fn emit_text(text: &str) -> String {
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let chars: Vec<char> = normalized.chars().collect();
    let mut out = String::new();
    let mut index = 0;
    while index < chars.len() {
        match chars[index] {
            '\n' => {
                out.push_str("<text:line-break/>");
                index += 1;
            }
            '\t' => {
                out.push_str("<text:tab/>");
                index += 1;
            }
            ' ' => {
                let start = index;
                while index < chars.len() && chars[index] == ' ' {
                    index += 1;
                }
                let count = index - start;
                if count > 1 || start == 0 || index == chars.len() {
                    out.push_str(&format!("<text:s text:c=\"{count}\"/>"));
                } else {
                    out.push(' ');
                }
            }
            character => {
                out.push_str(&xml_escape(&character.to_string()));
                index += 1;
            }
        }
    }
    out
}

fn emit_run(text: &str, style: TextStyle) -> String {
    let content = emit_text(text);
    if !style.bold && !style.italic && !style.underline && !style.strikethrough {
        return content;
    }
    let base = if style.bold && style.italic && style.underline {
        "BoldItalicUnderline"
    } else if style.bold && style.italic {
        "BoldItalic"
    } else if style.bold && style.underline {
        "BoldUnderline"
    } else if style.italic && style.underline {
        "ItalicUnderline"
    } else if style.bold {
        "Bold"
    } else if style.italic {
        "Italic"
    } else if style.underline {
        "Underline"
    } else {
        ""
    };
    let name = if style.strikethrough {
        format!("{base}Strike")
    } else {
        base.to_owned()
    };
    format!("<text:span text:style-name=\"ScriptCraftInline{name}\">{content}</text:span>")
}

pub fn write(doc: &Document) -> Result<Vec<u8>> {
    doc.validate()?;
    if doc.kind.is_long_form() {
        return write_novel(doc);
    }
    // Named styles carry screenplay semantics plus page geometry; inline runs carry emphasis.
    // This keeps the file editable in Writer and recognizable on a later Scrupulous import.
    let mut body = String::new();
    if doc.include_title_page {
        for field in TitleField::ALL {
            let value = doc.title_page.text(field);
            if value.trim().is_empty() {
                continue;
            }
            let format = doc.title_page.format(field);
            let name = title_field_name(field);
            body.push_str(&format!(
                "<text:p text:style-name=\"ScriptCraftTitle{name}\">{}</text:p>\n",
                emit_run(value, format.style)
            ));
        }
        if !doc.title_page.title.trim().is_empty() && !doc.paragraphs.is_empty() {
            body.push_str("<text:p text:style-name=\"ScriptCraftPageBreak\"/>\n");
        }
    }
    for paragraph in &doc.paragraphs {
        if paragraph.kind == Element::PageBreak {
            body.push_str("<text:p text:style-name=\"ScriptCraftPageBreak\"/>\n");
            continue;
        }
        let name = match paragraph.kind {
            Element::SceneHeading => "SceneHeading",
            Element::Action => "Action",
            Element::Character => "Character",
            Element::Dialogue => "Dialogue",
            Element::Parenthetical => "Parenthetical",
            Element::Transition => "Transition",
            Element::Shot => "Shot",
            Element::General => "General",
            Element::Centered => "Centered",
            Element::Lyrics => "Lyrics",
            Element::Section => "Section",
            Element::Synopsis => "Synopsis",
            Element::PageBreak => "PageBreak",
        };
        let content = crate::export_style_runs(doc, paragraph, paragraph.style)
            .into_iter()
            .map(|(text, style)| {
                if paragraph.kind.uppercase() {
                    emit_run(&text.to_uppercase(), style)
                } else {
                    emit_run(&text, style)
                }
            })
            .collect::<String>();
        body.push_str(&format!(
            "<text:p text:style-name=\"Scrupulous{name}\">{content}</text:p>\n"
        ));
    }

    let mut auto_styles = String::new();
    for name in [
        "SceneHeading",
        "Action",
        "Character",
        "Dialogue",
        "Parenthetical",
        "Transition",
        "Shot",
        "General",
        "Centered",
        "Lyrics",
        "Section",
        "Synopsis",
    ] {
        let (left, right, align, bold, upper) = match name {
            "Character" => ("2in", "0in", "start", false, true),
            "Dialogue" | "Lyrics" => ("1in", "1.5in", "start", false, false),
            "Parenthetical" => ("1.5in", "2in", "start", false, false),
            "Transition" => ("0in", "0in", "end", false, true),
            "Shot" => ("0in", "0in", "start", true, true),
            "Centered" => ("0in", "0in", "center", false, false),
            "SceneHeading" => ("0in", "0in", "start", true, true),
            "Section" => ("0in", "0in", "start", true, false),
            _ => ("0in", "0in", "start", false, false),
        };
        let props = format!(
            "<style:paragraph-properties fo:margin-left=\"{left}\" fo:margin-right=\"{right}\" fo:text-align=\"{align}\" fo:margin-top=\"0.08in\" fo:margin-bottom=\"0.08in\"/>"
        );
        let mut text_props = String::from(
            "<style:text-properties style:font-name=\"Courier Prime\" fo:font-family=\"Courier Prime\" fo:font-size=\"12pt\"",
        );
        if bold {
            text_props.push_str(" fo:font-weight=\"bold\"");
        }
        if upper {
            text_props.push_str(" fo:text-transform=\"uppercase\"");
        }
        text_props.push_str("/>");
        auto_styles.push_str(&format!("<style:style style:name=\"Scrupulous{name}\" style:family=\"paragraph\">{props}{text_props}</style:style>"));
    }
    for (name, style) in [
        ("Bold", " fo:font-weight=\"bold\""),
        ("Italic", " fo:font-style=\"italic\""),
        ("Underline", " style:text-underline-style=\"solid\""),
        (
            "BoldItalic",
            " fo:font-weight=\"bold\" fo:font-style=\"italic\"",
        ),
        (
            "BoldUnderline",
            " fo:font-weight=\"bold\" style:text-underline-style=\"solid\"",
        ),
        (
            "ItalicUnderline",
            " fo:font-style=\"italic\" style:text-underline-style=\"solid\"",
        ),
        (
            "BoldItalicUnderline",
            " fo:font-weight=\"bold\" fo:font-style=\"italic\" style:text-underline-style=\"solid\"",
        ),
    ] {
        auto_styles.push_str(&format!("<style:style style:name=\"ScriptCraftInline{name}\" style:family=\"text\"><style:text-properties{style}/></style:style>"));
        auto_styles.push_str(&format!("<style:style style:name=\"ScriptCraftInline{name}Strike\" style:family=\"text\"><style:text-properties{style} style:text-line-through-style=\"solid\"/></style:style>"));
    }
    auto_styles.push_str("<style:style style:name=\"ScriptCraftInlineStrike\" style:family=\"text\"><style:text-properties style:text-line-through-style=\"solid\"/></style:style>");
    for field in TitleField::ALL {
        let format = doc.title_page.format(field);
        let align = match format.alignment {
            TitleAlignment::Left => "start",
            TitleAlignment::Center => "center",
            TitleAlignment::Right => "end",
            TitleAlignment::Justify => "justify",
        };
        let mut props = String::from(
            "<style:text-properties style:font-name=\"Courier Prime\" fo:font-family=\"Courier Prime\" fo:font-size=\"12pt\"",
        );
        if format.style.bold {
            props.push_str(" fo:font-weight=\"bold\"");
        }
        if format.style.italic {
            props.push_str(" fo:font-style=\"italic\"");
        }
        if format.style.underline {
            props.push_str(" style:text-underline-style=\"solid\"");
        }
        if format.strikethrough {
            props.push_str(" style:text-line-through-style=\"solid\"");
        }
        if format.uppercase {
            props.push_str(" fo:text-transform=\"uppercase\"");
        }
        props.push_str("/>");
        auto_styles.push_str(&format!("<style:style style:name=\"ScriptCraftTitle{}\" style:family=\"paragraph\"><style:paragraph-properties fo:text-align=\"{align}\" fo:margin-top=\"0.3in\" fo:margin-bottom=\"0.1in\"/>{props}</style:style>", title_field_name(field)));
    }
    auto_styles.push_str("<style:style style:name=\"ScriptCraftPageBreak\" style:family=\"paragraph\"><style:paragraph-properties fo:break-before=\"page\"/></style:style>");

    let content_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" office:version=\"1.2\"><office:font-face-decls><style:font-face style:name=\"Courier Prime\" svg:font-family=\"Courier Prime\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\"/></office:font-face-decls><office:automatic-styles>{auto_styles}</office:automatic-styles><office:body><office:text>{body}</office:text></office:body></office:document-content>"
    );
    let (page_width, page_height) = doc.paper.size();
    let styles_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-styles xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" office:version=\"1.2\"><office:styles><style:default-style style:family=\"paragraph\"><style:text-properties style:font-name=\"Courier Prime\" fo:font-family=\"Courier Prime\" fo:font-size=\"12pt\"/></style:default-style></office:styles><office:automatic-styles><style:page-layout style:name=\"pm1\"><style:page-layout-properties fo:page-width=\"{page_width:.2}pt\" fo:page-height=\"{page_height:.2}pt\" style:print-orientation=\"portrait\" fo:margin-top=\"1in\" fo:margin-bottom=\"1in\" fo:margin-left=\"1in\" fo:margin-right=\"1in\"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name=\"Default\" style:page-layout-name=\"pm1\"/></office:master-styles></office:document-styles>"
    );
    let title = xml_escape(&doc.title_page.title);
    let meta_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-meta xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" office:version=\"1.2\"><office:meta><meta:generator>Scrupulous</meta:generator><dc:title>{title}</dc:title></office:meta></office:document-meta>"
    );
    let settings_xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-settings xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\" office:version=\"1.2\"><office:settings/></office:document-settings>";
    let manifest_xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.2\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"application/vnd.oasis.opendocument.text\" manifest:version=\"1.2\"/><manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"styles.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"meta.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"settings.xml\" manifest:media-type=\"text/xml\"/></manifest:manifest>";
    let entries = [
        ("mimetype", MIME.as_bytes(), false),
        ("content.xml", content_xml.as_bytes(), true),
        ("styles.xml", styles_xml.as_bytes(), true),
        ("meta.xml", meta_xml.as_bytes(), true),
        ("settings.xml", settings_xml.as_bytes(), true),
        ("META-INF/manifest.xml", manifest_xml.as_bytes(), true),
    ];
    zip::pack(&entries)
}

fn write_novel(doc: &Document) -> Result<Vec<u8>> {
    let mut body = String::new();
    let has_title_page = doc.include_title_page && has_novel_title_page(doc);
    if has_title_page {
        for field in TitleField::ALL {
            let value = doc.title_page.text(field);
            if value.trim().is_empty() {
                continue;
            }
            let format = doc.title_page.format(field);
            let name = title_field_name(field);
            let mut style = format.style;
            style.strikethrough |= format.strikethrough;
            let value = if format.uppercase {
                value.to_uppercase()
            } else {
                value.to_owned()
            };
            body.push_str(&format!(
                "<text:p text:style-name=\"ScriptCraftNovelTitle{name}\">{}</text:p>\n",
                emit_run(&value, style)
            ));
        }
        body.push_str("<text:p text:style-name=\"ScriptCraftNovelPageBreak\"/>\n");
    }

    let (page_width, page_height) = doc.paper.size();
    let page_width_inches = page_width / 72.0;
    let first_definition = doc
        .paragraphs
        .iter()
        .find(|paragraph| paragraph.kind.is_printed())
        .map(|paragraph| doc.element_name(paragraph).to_owned());
    let mut first_printed_paragraph = true;
    for paragraph in &doc.paragraphs {
        if paragraph.kind == Element::PageBreak {
            body.push_str("<text:p text:style-name=\"ScriptCraftNovelPageBreak\"/>\n");
            continue;
        }
        if !paragraph.kind.is_printed() {
            continue;
        }
        let name = doc.element_name(paragraph);
        let base_style_name = novel_style_name(name);
        let style_name = if first_printed_paragraph && first_definition.as_deref() == Some(name) {
            format!("{base_style_name}First")
        } else {
            base_style_name
        };
        let content = crate::export_style_runs(doc, paragraph, doc.paragraph_style(paragraph))
            .into_iter()
            .map(|(text, style)| {
                if doc.element_format_ref(paragraph).uppercase {
                    emit_run(&text.to_uppercase(), style)
                } else {
                    emit_run(&text, style)
                }
            })
            .collect::<String>();
        match name {
            "Chapter Title" | "Part Heading" => body.push_str(&format!(
                "<text:h text:outline-level=\"1\" text:style-name=\"{style_name}\">{content}</text:h>\n"
            )),
            "Chapter Subtitle" => body.push_str(&format!(
                "<text:h text:outline-level=\"2\" text:style-name=\"{style_name}\">{content}</text:h>\n"
            )),
            _ => body.push_str(&format!(
                "<text:p text:style-name=\"{style_name}\">{content}</text:p>\n"
            )),
        }
        first_printed_paragraph = false;
    }

    let mut auto_styles = String::new();
    for definition in &doc.element_definitions {
        let style_name = novel_style_name(&definition.name);
        let align = match definition.alignment {
            TitleAlignment::Left => "start",
            TitleAlignment::Center => "center",
            TitleAlignment::Right => "end",
            TitleAlignment::Justify => "justify",
        };
        let left = (definition.left - 1.0).max(0.0);
        let right = (page_width_inches - definition.right - 1.0).max(0.0);
        let first_line = definition.first_line_indent;
        let break_before = if definition.start_new_page {
            " fo:break-before=\"page\""
        } else {
            ""
        };
        let paragraph_after = if doc.kind.is_academic_writing() {
            "0in"
        } else {
            "0.08in"
        };
        let paragraph_props = format!(
            "<style:paragraph-properties fo:margin-left=\"{left:.3}in\" fo:margin-right=\"{right:.3}in\" fo:margin-top=\"{:.3}in\" fo:margin-bottom=\"{paragraph_after}\" fo:text-align=\"{align}\" fo:line-height=\"{:.0}%\" fo:text-indent=\"{first_line:.3}in\"{break_before}/>",
            definition.space_before.max(0.0),
            definition.spacing.max(0.5) * 100.0
        );
        let text_props = odt_text_properties(
            definition.font_size,
            definition.style,
            false,
            definition.uppercase,
        );
        auto_styles.push_str(&format!(
            "<style:style style:name=\"{style_name}\" style:family=\"paragraph\">{paragraph_props}{text_props}</style:style>"
        ));
        if first_definition.as_deref() == Some(definition.name.as_str()) {
            let first_style_name = format!("{style_name}First");
            let first_paragraph_props = paragraph_props.replace(" fo:break-before=\"page\"", "");
            auto_styles.push_str(&format!(
                "<style:style style:name=\"{first_style_name}\" style:family=\"paragraph\">{first_paragraph_props}{text_props}</style:style>"
            ));
        }
    }
    for field in TitleField::ALL {
        let format = doc.title_page.format(field);
        let align = match format.alignment {
            TitleAlignment::Left => "start",
            TitleAlignment::Center => "center",
            TitleAlignment::Right => "end",
            TitleAlignment::Justify => "justify",
        };
        let size = if field == TitleField::Title {
            24.0
        } else {
            12.0
        };
        let props = format!(
            "<style:paragraph-properties fo:text-align=\"{align}\" fo:margin-top=\"0.3in\" fo:margin-bottom=\"0.1in\"/>{}",
            odt_text_properties(size, format.style, format.strikethrough, format.uppercase)
        );
        auto_styles.push_str(&format!(
            "<style:style style:name=\"ScriptCraftNovelTitle{}\" style:family=\"paragraph\">{props}</style:style>",
            title_field_name(field)
        ));
    }
    auto_styles.push_str("<style:style style:name=\"ScriptCraftNovelPageBreak\" style:family=\"paragraph\"><style:paragraph-properties fo:break-before=\"page\"/></style:style>");

    let content_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" office:version=\"1.2\"><office:font-face-decls><style:font-face style:name=\"Liberation Serif\" svg:font-family=\"Liberation Serif\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\"/></office:font-face-decls><office:automatic-styles>{auto_styles}</office:automatic-styles><office:body><office:text>{body}</office:text></office:body></office:document-content>"
    );
    let academic_header = doc.kind.is_academic_writing() && doc.header_footer.show_header;
    let header_style = if academic_header {
        "<style:style style:name=\"ScriptCraftAcademicHeader\" style:family=\"paragraph\"><style:paragraph-properties fo:text-align=\"end\" fo:margin-bottom=\"0in\"/><style:text-properties fo:font-size=\"12pt\"/></style:style>"
    } else {
        ""
    };
    let header_layout = if academic_header {
        "<style:header-style><style:header-footer-properties fo:min-height=\"0.2in\" fo:margin-bottom=\"0.1in\" style:dynamic-spacing=\"false\"/></style:header-style>"
    } else {
        ""
    };
    let running_header = if academic_header {
        format!(
            "<style:header><text:p text:style-name=\"ScriptCraftAcademicHeader\">{}</text:p></style:header>",
            odt_header_text(&doc.header_footer.header, doc)
        )
    } else {
        String::new()
    };
    let styles_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-styles xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" office:version=\"1.2\"><office:styles><style:default-style style:family=\"paragraph\"><style:text-properties style:font-name=\"Liberation Serif\" fo:font-family=\"Liberation Serif\" fo:font-size=\"12pt\"/></style:default-style>{header_style}</office:styles><office:automatic-styles><style:page-layout style:name=\"pm1\"><style:page-layout-properties fo:page-width=\"{page_width:.2}pt\" fo:page-height=\"{page_height:.2}pt\" style:print-orientation=\"portrait\" fo:margin-top=\"1in\" fo:margin-bottom=\"1in\" fo:margin-left=\"1in\" fo:margin-right=\"1in\"/>{header_layout}</style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name=\"Default\" style:page-layout-name=\"pm1\">{running_header}</style:master-page></office:master-styles></office:document-styles>"
    );
    let title = xml_escape(&doc.title_page.title);
    let meta_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-meta xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" office:version=\"1.2\"><office:meta><meta:generator>Scrupulous</meta:generator><dc:title>{title}</dc:title></office:meta></office:document-meta>"
    );
    let settings_xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-settings xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\" office:version=\"1.2\"><office:settings/></office:document-settings>";
    let manifest_xml = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.2\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"application/vnd.oasis.opendocument.text\" manifest:version=\"1.2\"/><manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"styles.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"meta.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"settings.xml\" manifest:media-type=\"text/xml\"/></manifest:manifest>";
    let entries = [
        ("mimetype", MIME.as_bytes(), false),
        ("content.xml", content_xml.as_bytes(), true),
        ("styles.xml", styles_xml.as_bytes(), true),
        ("meta.xml", meta_xml.as_bytes(), true),
        ("settings.xml", settings_xml.as_bytes(), true),
        ("META-INF/manifest.xml", manifest_xml.as_bytes(), true),
    ];
    zip::pack(&entries)
}

fn odt_header_text(template: &str, doc: &Document) -> String {
    let last_name = doc
        .paragraphs
        .iter()
        .find(|paragraph| doc.element_name(paragraph) == "MLA Name")
        .map(|paragraph| paragraph.text.trim())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| doc.title_page.author.trim())
        .split_whitespace()
        .last()
        .unwrap_or("");
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&xml_escape(&rest[..start]));
        let token_start = &rest[start + 2..];
        let Some(end) = token_start.find("}}") else {
            out.push_str(&xml_escape(&rest[start..]));
            return out;
        };
        let key = token_start[..end].trim();
        match key {
            "Last Name" => out.push_str(&xml_escape(last_name)),
            "Page" | "Page #" | "Label" => out.push_str(&format!(
                "<text:page-number>{}</text:page-number>",
                doc.header_footer.starting_page.max(1)
            )),
            "Title" | "File Name" | "FileName" => {
                out.push_str(&xml_escape(doc.title_page.title.trim()))
            }
            "Author" => out.push_str(&xml_escape(doc.title_page.author.trim())),
            "Date" | "Last Revised" => out.push_str(&xml_escape(doc.title_page.draft_date.trim())),
            "Scene" | "Recipient" => {}
            _ => out.push_str(&xml_escape(&rest[start..end + 4])),
        }
        rest = &token_start[end + 2..];
    }
    out.push_str(&xml_escape(rest));
    out
}

fn has_novel_title_page(doc: &Document) -> bool {
    TitleField::ALL
        .iter()
        .any(|field| !doc.title_page.text(*field).trim().is_empty())
}

fn novel_style_name(name: &str) -> String {
    let normalized: String = name
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect();
    format!("ScriptCraftNovel{normalized}")
}

fn odt_text_properties(
    font_size: f32,
    style: TextStyle,
    strikethrough: bool,
    uppercase: bool,
) -> String {
    let mut props = format!(
        "<style:text-properties style:font-name=\"Liberation Serif\" fo:font-family=\"Liberation Serif\" fo:font-size=\"{font_size:.1}pt\""
    );
    if style.bold {
        props.push_str(" fo:font-weight=\"bold\"");
    }
    if style.italic {
        props.push_str(" fo:font-style=\"italic\"");
    }
    if style.underline {
        props.push_str(" style:text-underline-style=\"solid\"");
    }
    if style.strikethrough || strikethrough {
        props.push_str(" style:text-line-through-style=\"solid\"");
    }
    if uppercase {
        props.push_str(" fo:text-transform=\"uppercase\"");
    }
    props.push_str("/>");
    props
}
