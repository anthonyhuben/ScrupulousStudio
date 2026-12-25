//! EPUB import and screenplay/novel ebook export adapters.
use crate::{Error, Result, xml_escape, zip};
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use scrupulous_studio_doc::{Document, Element, Paragraph, TextStyle, TitleAlignment, TitleField};
use std::collections::{HashMap, HashSet};

const EPUB_MIMETYPE: &str = "application/epub+zip";

#[derive(Clone, Debug)]
enum XmlChild {
    Element(XmlNode),
    Text(String),
}

#[derive(Clone, Debug)]
struct XmlNode {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<XmlChild>,
}

impl XmlNode {
    fn local_name(name: &str) -> &str {
        name.rsplit(':').next().unwrap_or(name)
    }

    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| Self::local_name(key) == name)
            .map(|(_, value)| value.as_str())
    }

    fn children_named(&self, name: &str) -> impl Iterator<Item = &XmlNode> {
        self.children.iter().filter_map(move |child| match child {
            XmlChild::Element(node) if Self::local_name(&node.name) == name => Some(node),
            _ => None,
        })
    }

    fn child(&self, name: &str) -> Option<&XmlNode> {
        self.children_named(name).next()
    }

    fn text_content(&self) -> String {
        let mut out = String::new();
        for child in &self.children {
            match child {
                XmlChild::Text(text) => out.push_str(text),
                XmlChild::Element(node) => out.push_str(&node.text_content()),
            }
        }
        out
    }
}

fn invalid(message: impl std::fmt::Display) -> Error {
    Error::Invalid(format!("Invalid EPUB document: {message}"))
}

fn start_node(event: &BytesStart<'_>) -> Result<XmlNode> {
    let name = event.name().as_ref().to_owned();
    let mut attrs = Vec::new();
    for attr in event.attributes() {
        let attr = attr.map_err(invalid)?;
        let key = attr.key.as_ref().to_owned();
        let raw_value = attr.value.as_ref();
        let value = crate::html::decode_html_entities(&raw_value);
        attrs.push((key, value));
    }
    Ok(XmlNode {
        name,
        attrs,
        children: Vec::new(),
    })
}

fn append_node(stack: &mut [XmlNode], root: &mut Option<XmlNode>, node: XmlNode) -> Result<()> {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(XmlChild::Element(node));
    } else if root.replace(node).is_some() {
        return Err(invalid("multiple XML root elements"));
    }
    Ok(())
}

fn parse_xml(bytes: &[u8]) -> Result<XmlNode> {
    if bytes.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
        return Err(invalid("an XML part exceeds 16 MiB"));
    }
    let xml = crate::decode_text(bytes);
    let mut reader = Reader::from_str(xml.trim_start_matches('\u{feff}'));
    reader.config_mut().check_comments = true;
    let mut stack = Vec::new();
    let mut root = None;
    let mut count = 0usize;
    loop {
        match reader.read_event().map_err(invalid)? {
            Event::Start(event) => {
                count += 1;
                if stack.len() >= 128 || count > 200_000 {
                    return Err(invalid("XML structure limit exceeded"));
                }
                stack.push(start_node(&event)?);
            }
            Event::Empty(event) => {
                count += 1;
                if stack.len() >= 128 || count > 200_000 {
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
                let raw_text = event.xml_content(quick_xml::XmlVersion::Implicit1_0);
                let text = crate::html::decode_html_entities(&raw_text);
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(XmlChild::Text(text));
                } else if !text.trim().is_empty() {
                    return Err(invalid("text outside the root element"));
                }
            }
            Event::CData(event) => {
                let text = event
                    .xml_content(quick_xml::XmlVersion::Implicit1_0)
                    .into_owned();
                stack
                    .last_mut()
                    .ok_or_else(|| invalid("CDATA outside the root element"))?
                    .children
                    .push(XmlChild::Text(text));
            }
            Event::GeneralRef(event) => {
                let name = event.as_ref();
                let text = if name.starts_with('#') {
                    event
                        .resolve_char_ref()
                        .map_err(invalid)?
                        .ok_or_else(|| invalid("invalid numeric character reference"))?
                        .to_string()
                } else {
                    quick_xml::escape::resolve_predefined_entity(&name)
                        .map(|value| value.to_owned())
                        .or_else(|| {
                            crate::html::decode_named_entity(&name, true)
                                .map(|value| value.to_string())
                        })
                        .unwrap_or_else(|| format!("&{name};"))
                };
                stack
                    .last_mut()
                    .ok_or_else(|| invalid("entity outside the root element"))?
                    .children
                    .push(XmlChild::Text(text));
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !stack.is_empty() {
        return Err(invalid("unclosed XML element"));
    }
    root.ok_or_else(|| invalid("missing XML root element"))
}

fn decode_href(value: &str) -> Result<String> {
    let value = value.split(['?', '#']).next().unwrap_or(value);
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return Err(invalid("malformed percent-encoded package path"));
            }
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).map_err(invalid)?;
            let byte = u8::from_str_radix(hex, 16)
                .map_err(|_| invalid("malformed percent-encoded package path"))?;
            decoded.push(byte);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(decoded).map_err(invalid)
}

fn normalize_package_path(base_file: Option<&str>, href: &str) -> Result<String> {
    let href = decode_href(href)?;
    if href.starts_with('/') || href.contains('\\') || href.contains(':') {
        return Err(invalid(
            "absolute or external package paths are not supported",
        ));
    }
    let mut components: Vec<&str> = Vec::new();
    if let Some(base_file) = base_file {
        if let Some(directory) = base_file.rsplit_once('/') {
            components.extend(directory.0.split('/').filter(|part| !part.is_empty()));
        }
    }
    for component in href.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                if components.pop().is_none() {
                    return Err(invalid("package path escapes the archive root"));
                }
            }
            value => components.push(value),
        }
    }
    if components.is_empty() {
        return Err(invalid("empty package path"));
    }
    Ok(components.join("/"))
}

fn child_text(parent: &XmlNode, name: &str) -> Option<String> {
    parent
        .children_named(name)
        .map(XmlNode::text_content)
        .map(|text| normalize_inline_text(&text))
        .find(|text| !text.is_empty())
}

fn normalize_inline_text(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn has_token(value: &str, expected: &str) -> bool {
    value
        .split_whitespace()
        .any(|part| part.rsplit(':').next() == Some(expected))
}

#[derive(Clone)]
struct ManifestItem {
    href: String,
    media_type: String,
    properties: String,
}

fn parse_package(package: &XmlNode, package_path: &str) -> Result<Vec<String>> {
    if XmlNode::local_name(&package.name) != "package" {
        return Err(invalid("package document has the wrong root element"));
    }
    let manifest = package
        .child("manifest")
        .ok_or_else(|| invalid("package manifest is missing"))?;
    let mut items = HashMap::new();
    for item in manifest.children_named("item") {
        let (Some(id), Some(href), Some(media_type)) =
            (item.attr("id"), item.attr("href"), item.attr("media-type"))
        else {
            continue;
        };
        items.insert(
            id.to_owned(),
            ManifestItem {
                href: href.to_owned(),
                media_type: media_type.to_ascii_lowercase(),
                properties: item.attr("properties").unwrap_or_default().to_owned(),
            },
        );
    }
    let spine = package
        .child("spine")
        .ok_or_else(|| invalid("package spine is missing"))?;
    let mut spine_paths = Vec::new();
    for itemref in spine.children_named("itemref") {
        if itemref.attr("linear") == Some("no") {
            continue;
        }
        let Some(idref) = itemref.attr("idref") else {
            continue;
        };
        let Some(item) = items.get(idref) else {
            continue;
        };
        if item.media_type == "application/xhtml+xml"
            && !item
                .properties
                .split_whitespace()
                .any(|property| property == "nav")
        {
            spine_paths.push(normalize_package_path(Some(package_path), &item.href)?);
        }
    }
    Ok(spine_paths)
}

#[derive(Clone, Debug)]
struct ContentBlock {
    text: String,
    definition: &'static str,
    style: TextStyle,
}

fn is_block(name: &str) -> bool {
    matches!(
        name,
        "p" | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "li"
            | "pre"
            | "address"
            | "dt"
            | "dd"
            | "blockquote"
            | "td"
            | "th"
    )
}

fn has_block_descendant(node: &XmlNode) -> bool {
    node.children.iter().any(|child| match child {
        XmlChild::Element(child) => {
            is_block(XmlNode::local_name(&child.name)) || has_block_descendant(child)
        }
        XmlChild::Text(_) => false,
    })
}

fn has_title_page_marker(node: &XmlNode) -> bool {
    let class = node.attr("class").unwrap_or_default().to_ascii_lowercase();
    if node
        .attr("type")
        .is_some_and(|value| has_token(value, "titlepage"))
        || class
            .split_whitespace()
            .any(|part| matches!(part, "title-page" | "titlepage"))
    {
        return true;
    }
    node.children.iter().any(|child| match child {
        XmlChild::Element(child) => has_title_page_marker(child),
        XmlChild::Text(_) => false,
    })
}

fn is_ignored(node: &XmlNode) -> bool {
    matches!(
        XmlNode::local_name(&node.name),
        "head" | "script" | "style" | "nav" | "svg" | "noscript"
    )
}

fn node_text(node: &XmlNode, out: &mut String) {
    if node
        .attr("type")
        .is_some_and(|value| has_token(value, "pagebreak"))
    {
        return;
    }
    match XmlNode::local_name(&node.name) {
        "head" | "script" | "style" | "nav" | "svg" | "noscript" => return,
        "br" => {
            out.push('\n');
            return;
        }
        "img" => {
            if let Some(alt) = node.attr("alt") {
                out.push_str(alt);
            }
            return;
        }
        _ => {}
    }
    for child in &node.children {
        match child {
            XmlChild::Text(text) => out.push_str(text),
            XmlChild::Element(child) => node_text(child, out),
        }
    }
}

fn node_style(node: &XmlNode, mut style: TextStyle, found: &mut TextStyle) {
    match XmlNode::local_name(&node.name) {
        "b" | "strong" => style.bold = true,
        "i" | "em" => style.italic = true,
        "u" => style.underline = true,
        "s" | "strike" | "del" => style.strikethrough = true,
        _ => {}
    }
    if let Some(value) = node.attr("style") {
        let value = value.to_ascii_lowercase();
        style.bold |= value.contains("font-weight: bold") || value.contains("font-weight:bold");
        style.italic |= value.contains("font-style: italic") || value.contains("font-style:italic");
        style.underline |= value.contains("text-decoration: underline")
            || value.contains("text-decoration:underline");
        style.strikethrough |= value.contains("line-through");
    }
    found.bold |= style.bold;
    found.italic |= style.italic;
    found.underline |= style.underline;
    found.strikethrough |= style.strikethrough;
    for child in &node.children {
        if let XmlChild::Element(child) = child {
            node_style(child, style, found);
        }
    }
}

fn block_style(node: &XmlNode) -> TextStyle {
    let mut style = TextStyle::default();
    node_style(node, TextStyle::default(), &mut style);
    style
}

fn styled_html_text(text: &str, style: TextStyle) -> String {
    let mut text = xml_escape(text);
    if style.underline {
        text = format!("<u>{text}</u>");
    }
    if style.strikethrough {
        text = format!("<s>{text}</s>");
    }
    if style.italic {
        text = format!("<em>{text}</em>");
    }
    if style.bold {
        text = format!("<strong>{text}</strong>");
    }
    text
}

fn normalize_block_text(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .split('\n')
        .map(normalize_inline_text)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

fn block_definition(node: &XmlNode, in_quote: bool, in_verse: bool) -> &'static str {
    let name = XmlNode::local_name(&node.name);
    let class = node.attr("class").unwrap_or_default().to_ascii_lowercase();
    let epub_type = node.attr("type").unwrap_or_default().to_ascii_lowercase();
    let contains = |value: &str| has_token(&class, value) || has_token(&epub_type, value);
    if in_quote || name == "blockquote" || contains("blockquote") {
        "Block Quote"
    } else if in_verse
        || name == "pre"
        || contains("poem")
        || contains("poetry")
        || contains("verse")
    {
        "Poetry / Verse"
    } else if contains("part") {
        "Part Heading"
    } else if contains("epigraph") {
        "Epigraph"
    } else if contains("attribution") {
        "Attribution"
    } else if contains("subtitle") {
        "Chapter Subtitle"
    } else if name == "h1"
        || contains("scene-heading")
        || contains("chapter")
        || class
            .split_whitespace()
            .any(|part| part.starts_with("chapter-"))
        || contains("title")
    {
        "Chapter Title"
    } else if matches!(name, "h2" | "h3" | "h4" | "h5" | "h6") {
        "Chapter Subtitle"
    } else if contains("flush") || contains("noindent") {
        "Flush Paragraph"
    } else {
        "Body Text"
    }
}

fn collect_blocks(node: &XmlNode, in_quote: bool, in_verse: bool, out: &mut Vec<ContentBlock>) {
    if is_ignored(node) {
        return;
    }
    let name = XmlNode::local_name(&node.name);
    let class = node.attr("class").unwrap_or_default().to_ascii_lowercase();
    let in_quote = in_quote || name == "blockquote";
    let in_verse = in_verse
        || class
            .split_whitespace()
            .any(|part| matches!(part, "poem" | "poetry" | "verse" | "stanza"));

    if name == "hr"
        || class
            .split_whitespace()
            .any(|part| matches!(part, "scene-break" | "separator"))
    {
        out.push(ContentBlock {
            text: String::new(),
            definition: "Scene Break",
            style: TextStyle::default(),
        });
        return;
    }

    if is_block(name) {
        let has_nested_block = has_block_descendant(node);
        if !has_nested_block
            || matches!(name, "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "pre")
        {
            let mut text = String::new();
            node_text(node, &mut text);
            let text = normalize_block_text(&text);
            if !text.is_empty() {
                let definition = block_definition(node, in_quote, in_verse);
                let text = if name == "li" {
                    format!("• {text}")
                } else {
                    text
                };
                out.push(ContentBlock {
                    text,
                    definition,
                    style: block_style(node),
                });
            }
            return;
        }
    }

    if matches!(name, "div" | "section" | "article") && !has_block_descendant(node) {
        let mut text = String::new();
        node_text(node, &mut text);
        let text = normalize_block_text(&text);
        if !text.is_empty() {
            out.push(ContentBlock {
                text,
                definition: block_definition(node, in_quote, in_verse),
                style: block_style(node),
            });
        }
        return;
    }

    for child in &node.children {
        if let XmlChild::Element(child) = child {
            collect_blocks(child, in_quote, in_verse, out);
        }
    }
}

fn load_package(bytes: &[u8]) -> Result<(String, Option<String>, Vec<String>)> {
    if !bytes.starts_with(b"PK\x03\x04") {
        return Err(invalid("file is not a ZIP archive"));
    }
    let initial_entries = zip::unpack_selected(
        bytes,
        scrupulous_studio_doc::MAX_FILE_BYTES,
        scrupulous_studio_doc::MAX_FILE_BYTES,
        |path| path == "mimetype" || path == "META-INF/container.xml",
    )?;
    let mimetype = zip::find_entry(&initial_entries, "mimetype")
        .ok_or_else(|| invalid("mimetype entry is missing"))?;
    if std::str::from_utf8(mimetype).map_err(invalid)?.trim() != EPUB_MIMETYPE {
        return Err(invalid("mimetype entry is not application/epub+zip"));
    }
    let container = zip::find_entry(&initial_entries, "META-INF/container.xml")
        .ok_or_else(|| invalid("META-INF/container.xml is missing"))?;
    let container = parse_xml(container)?;
    let rootfile = container
        .child("rootfiles")
        .and_then(|rootfiles| rootfiles.child("rootfile"))
        .and_then(|rootfile| rootfile.attr("full-path"))
        .ok_or_else(|| invalid("package document path is missing"))?;
    let package_path = normalize_package_path(None, rootfile)?;
    let package_entries = zip::unpack_selected(
        bytes,
        scrupulous_studio_doc::MAX_FILE_BYTES,
        scrupulous_studio_doc::MAX_FILE_BYTES,
        |path| path == package_path.as_str(),
    )?;
    let package_data = zip::find_entry(&package_entries, &package_path)
        .ok_or_else(|| invalid("package document could not be read"))?;
    let package = parse_xml(package_data)?;
    let metadata = package
        .child("metadata")
        .ok_or_else(|| invalid("package metadata is missing"))?;
    let title = child_text(metadata, "title").unwrap_or_default();
    let author = child_text(metadata, "creator").filter(|value| !value.is_empty());
    let spine_paths = parse_package(&package, &package_path)?;
    if spine_paths.is_empty() {
        return Err(invalid("package spine contains no XHTML reading content"));
    }
    Ok((title, author, spine_paths))
}

/// Reads the EPUB reading order into a Novel document. Images and other non-text assets are skipped.
pub fn read(bytes: &[u8]) -> Result<Document> {
    let (title, author, spine_paths) = load_package(bytes)?;
    let selected_paths: HashSet<String> = spine_paths.iter().cloned().collect();
    // EPUB's OPF spine defines reading order. Ignore unreferenced XHTML and media files so
    // navigation pages or archived resources do not accidentally become novel paragraphs.
    let entries = zip::unpack_selected(
        bytes,
        scrupulous_studio_doc::MAX_FILE_BYTES,
        scrupulous_studio_doc::MAX_FILE_BYTES,
        |path| selected_paths.contains(path),
    )?;

    let mut document = Document::new_novel();
    if !title.is_empty() {
        document.title_page.title = title;
    }
    if let Some(author) = author {
        document.title_page.author = author;
        document.title_page.credit = "By".into();
    }

    let mut paragraphs = Vec::new();
    for path in &spine_paths {
        // Missing archive members are skipped so the remaining book can still open.
        // Reporting the missing spine path would make a partial import visible to the reader.
        let Some(content) = zip::find_entry(&entries, path) else {
            continue;
        };
        let root = parse_xml(content)?;
        if has_title_page_marker(&root) {
            continue;
        }
        let mut blocks = Vec::new();
        collect_blocks(&root, false, false, &mut blocks);
        let mut first_body_paragraph = true;
        let mut first_after_heading = false;
        for block in blocks {
            let mut definition = block.definition;
            if matches!(
                definition,
                "Chapter Title" | "Chapter Subtitle" | "Part Heading"
            ) {
                first_after_heading = true;
            } else if definition == "Body Text" {
                if first_body_paragraph || first_after_heading {
                    definition = "First Paragraph";
                }
                first_body_paragraph = false;
                first_after_heading = false;
            }

            let id = document.allocate_id()?;
            let element = document
                .element_definitions
                .iter()
                .find(|entry| entry.name == definition)
                .ok_or_else(|| {
                    invalid(format!("novel paragraph style {definition} is unavailable"))
                })?;
            let mut paragraph = Paragraph::new(id, element.kind(), block.text);
            paragraph.definition = Some(definition.into());
            paragraph.style = block.style;
            paragraphs.push(paragraph);
            if paragraphs.len() > scrupulous_studio_doc::MAX_PARAGRAPHS {
                return Err(invalid(
                    "reading order contains more than 50,000 paragraphs",
                ));
            }
        }
    }
    if paragraphs.is_empty() {
        return Err(invalid("no readable text was found in the EPUB spine"));
    }
    document.paragraphs = paragraphs;
    document.validate()?;
    Ok(document)
}

pub fn write(doc: &Document) -> Result<Vec<u8>> {
    write_with_options(doc, true)
}

pub fn write_with_options(doc: &Document, include_navigation_links: bool) -> Result<Vec<u8>> {
    let is_novel = doc.kind.is_novel();
    let has_title_page = doc.include_title_page && has_title_page_content(doc);
    let title = if doc.title_page.title.trim().is_empty() {
        if is_novel { "Novel" } else { "Screenplay" }
    } else {
        &doc.title_page.title
    };
    let author = if doc.title_page.author.trim().is_empty() {
        "Unknown"
    } else {
        &doc.title_page.author
    };

    let mimetype = b"application/epub+zip";

    // EPUB readers require this exact mimetype entry to be first and uncompressed in the ZIP;
    // package XML and XHTML can then be compressed normally.

    let container_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#;

    let screenplay_css = r#"
body {
  font-family: "Courier Prime", "Courier New", Courier, monospace;
  font-size: 1em;
  line-height: 1.2;
  margin: 1.5em;
  color: #111;
  background-color: #fff;
}
.title-page {
  text-align: center;
  margin-top: 25%;
  page-break-after: always;
}
.title-page h1 {
  font-size: 1.6em;
  text-decoration: underline;
  margin-bottom: 1em;
}
.title-page .byline {
  margin-bottom: 0.5em;
}
.title-page .author {
  font-size: 1.2em;
  margin-bottom: 2em;
}
.scene {
  margin-top: 2em;
  page-break-inside: avoid;
}
.scene-heading {
  font-weight: bold;
  text-transform: uppercase;
  margin-top: 1.5em;
  margin-bottom: 0.75em;
}
.action {
  margin-bottom: 0.75em;
}
.character {
  margin-left: 35%;
  margin-top: 1em;
  margin-bottom: 0;
  font-weight: bold;
  text-transform: uppercase;
}
.parenthetical {
  margin-left: 28%;
  margin-right: 28%;
  margin-bottom: 0;
  font-style: italic;
}
.dialogue {
  margin-left: 18%;
  margin-right: 20%;
  margin-bottom: 0.75em;
}
.transition {
  margin-left: 60%;
  margin-top: 1em;
  margin-bottom: 0.75em;
  text-transform: uppercase;
}
.shot {
  font-weight: bold;
  margin-top: 1em;
  margin-bottom: 0.5em;
  text-transform: uppercase;
}
"#;
    let novel_css = r#"
body { font-family: Georgia, "Times New Roman", serif; font-size: 1em; line-height: 1.7;
  margin: 1.25em; color: #111; background-color: #fff; }
.title-page { text-align: center; margin-top: 25%; page-break-after: always; }
.title-page h1 { font-size: 1.8em; margin-bottom: 1.5em; }
.title-page-field { white-space: pre-wrap; margin: .5em 0; }
.align-left { text-align: left; } .align-center { text-align: center; }
.align-right { text-align: right; } .align-justify { text-align: justify; }
.chapter-title, .part-heading { text-align: center; margin: 2em 0; }
.chapter-title { font-size: 1.65em; font-style: italic; text-transform: uppercase; }
.part-heading { font-size: 1.8em; }
.chapter-subtitle { text-align: center; font-style: normal; margin: 1em 0 2em; }
.first-paragraph, .flush-paragraph { text-indent: 0; margin: 0; }
.first-paragraph::first-line { font-variant: small-caps; }
.body-text { text-indent: 1.5em; margin: 0; text-align: justify; }
.poetry { margin: 1em 0 1em 2em; white-space: pre-wrap; }
.block-quote, .epigraph { margin: 1em 2em; }
.attribution { text-align: right; margin: 0 2em 1em; }
.scene-break { text-align: center; margin: 2em 0; }
.page-break { break-before: page; page-break-before: always; }
"#;
    let styles_css = if is_novel { novel_css } else { screenplay_css };

    let mut script_html = String::new();
    script_html.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    script_html.push_str("<!DOCTYPE html>\n");
    script_html.push_str("<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" lang=\"en\">\n");
    script_html.push_str("<head>\n");
    script_html.push_str(&format!("  <title>{}</title>\n", xml_escape(title)));
    script_html.push_str("  <link rel=\"stylesheet\" type=\"text/css\" href=\"styles.css\"/>\n");
    script_html.push_str("</head>\n<body>\n");

    let mut toc_entries: Vec<(String, String)> = Vec::new();
    if is_novel {
        script_html.push_str(&write_novel_epub_body(doc, &mut toc_entries));
    } else {
        let mut in_scene = false;
        let mut scene_index = 0;
        for p in &doc.paragraphs {
            if !p.kind.is_printed() {
                continue;
            }
            let runs = crate::export_style_runs(doc, p, p.style);
            let rendered = |uppercase| {
                runs.iter()
                    .map(|(text, style)| {
                        if uppercase {
                            styled_html_text(&text.to_uppercase(), *style)
                        } else {
                            styled_html_text(text, *style)
                        }
                    })
                    .collect::<String>()
            };
            let escaped = rendered(false);
            let upper = rendered(true);
            match p.kind {
                Element::SceneHeading => {
                    if in_scene {
                        script_html.push_str("</section>\n");
                    }
                    scene_index += 1;
                    let id = format!("scene-{}", scene_index);
                    script_html.push_str(&format!("<section class=\"scene\" id=\"{id}\">\n"));
                    script_html
                        .push_str(&format!("  <h2 class=\"scene-heading\">{}</h2>\n", upper));
                    toc_entries.push((id, runs.iter().map(|(text, _)| text.as_str()).collect()));
                    in_scene = true;
                }
                Element::Action | Element::General => {
                    script_html.push_str(&format!("  <p class=\"action\">{escaped}</p>\n"));
                }
                Element::Character => {
                    script_html.push_str(&format!("  <p class=\"character\">{}</p>\n", upper));
                }
                Element::Parenthetical => {
                    let trimmed = escaped.trim();
                    let wrapped = if trimmed.starts_with('(') && trimmed.ends_with(')') {
                        trimmed.to_string()
                    } else {
                        format!("({trimmed})")
                    };
                    script_html.push_str(&format!("  <p class=\"parenthetical\">{wrapped}</p>\n"));
                }
                Element::Dialogue => {
                    script_html.push_str(&format!("  <p class=\"dialogue\">{escaped}</p>\n"));
                }
                Element::Transition => {
                    script_html.push_str(&format!("  <p class=\"transition\">{}</p>\n", upper));
                }
                Element::Shot => {
                    script_html.push_str(&format!("  <p class=\"shot\">{}</p>\n", upper));
                }
                Element::PageBreak => {}
                _ => {
                    script_html.push_str(&format!("  <p class=\"action\">{escaped}</p>\n"));
                }
            }
        }
        if in_scene {
            script_html.push_str("</section>\n");
        }
    }
    script_html.push_str("</body>\n</html>\n");

    // Title page HTML
    let mut title_html = String::new();
    title_html.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    title_html.push_str("<!DOCTYPE html>\n");
    title_html.push_str("<html xmlns=\"http://www.w3.org/1999/xhtml\" lang=\"en\">\n");
    title_html.push_str("<head>\n");
    title_html.push_str(&format!("  <title>{}</title>\n", xml_escape(title)));
    title_html.push_str("  <link rel=\"stylesheet\" type=\"text/css\" href=\"styles.css\"/>\n");
    title_html.push_str("</head>\n<body>\n");
    title_html.push_str("<div class=\"title-page\">\n");
    if is_novel {
        for field in TitleField::ALL {
            let text = doc.title_page.text(field);
            if text.trim().is_empty() {
                continue;
            }
            let format = doc.title_page.format(field);
            let class = epub_alignment_class(format.alignment);
            let display_text = if format.uppercase {
                text.to_uppercase()
            } else {
                text.to_owned()
            };
            let mut title_style = format.style;
            title_style.strikethrough |= format.strikethrough;
            let content = styled_html_text(&display_text, title_style);
            if field == TitleField::Title {
                title_html.push_str(&format!(
                    "  <h1 class=\"title-page-field {class}\">{content}</h1>\n"
                ));
            } else {
                title_html.push_str(&format!(
                    "  <div class=\"title-page-field {class}\">{content}</div>\n"
                ));
            }
        }
    } else {
        title_html.push_str(&format!("  <h1>{}</h1>\n", xml_escape(title)));
        title_html.push_str("  <div class=\"byline\">written by</div>\n");
        title_html.push_str(&format!(
            "  <div class=\"author\">{}</div>\n",
            xml_escape(author)
        ));
    }
    title_html.push_str("</div>\n</body>\n</html>\n");

    // Keep the EPUB 3 navigation document in the package even when scene and chapter links
    // are disabled. Links here target generated IDs in the reading content.
    let mut nav_html = String::new();
    nav_html.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    nav_html.push_str("<!DOCTYPE html>\n");
    nav_html.push_str("<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" lang=\"en\">\n");
    nav_html.push_str("<head><title>Table of Contents</title></head>\n<body>\n");
    nav_html.push_str("<nav epub:type=\"toc\" id=\"toc\">\n<h1>Table of Contents</h1>\n<ol>\n");
    if has_title_page {
        nav_html.push_str("  <li><a href=\"title.xhtml\">Title Page</a></li>\n");
    }
    if include_navigation_links {
        for (id, heading) in &toc_entries {
            nav_html.push_str(&format!(
                "  <li><a href=\"script.xhtml#{id}\">{}</a></li>\n",
                xml_escape(heading)
            ));
        }
    }
    nav_html.push_str("</ol>\n</nav>\n</body>\n</html>\n");

    // The manifest registers all generated resources. The spine determines which XHTML
    // files appear in reading order, with the optional title page ahead of the body.
    let mut opf = String::new();
    opf.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    opf.push_str("<package xmlns=\"http://www.idpf.org/2007/opf\" unique-identifier=\"BookId\" version=\"3.0\">\n");
    opf.push_str("  <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n");
    let identifier_kind = if is_novel { "novel" } else { "screenplay" };
    opf.push_str(&format!(
        "    <dc:identifier id=\"BookId\">urn:uuid:scriptcraft-{identifier_kind}</dc:identifier>\n"
    ));
    opf.push_str(&format!("    <dc:title>{}</dc:title>\n", xml_escape(title)));
    opf.push_str(&format!(
        "    <dc:creator>{}</dc:creator>\n",
        xml_escape(author)
    ));
    opf.push_str("    <dc:language>en</dc:language>\n");
    opf.push_str("  </metadata>\n");
    opf.push_str("  <manifest>\n");
    opf.push_str("    <item id=\"styles\" href=\"styles.css\" media-type=\"text/css\"/>\n");
    if has_title_page {
        opf.push_str(
            "    <item id=\"title\" href=\"title.xhtml\" media-type=\"application/xhtml+xml\"/>\n",
        );
    }
    opf.push_str(
        "    <item id=\"script\" href=\"script.xhtml\" media-type=\"application/xhtml+xml\"/>\n",
    );
    opf.push_str("    <item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>\n");
    opf.push_str("  </manifest>\n");
    opf.push_str("  <spine>\n");
    if has_title_page {
        opf.push_str("    <itemref idref=\"title\"/>\n");
    }
    opf.push_str("    <itemref idref=\"script\"/>\n");
    opf.push_str("  </spine>\n");
    opf.push_str("</package>\n");

    let mut entries: Vec<(&str, &[u8], bool)> = vec![
        ("mimetype", mimetype.as_slice(), false),
        ("META-INF/container.xml", container_xml.as_bytes(), true),
        ("OEBPS/content.opf", opf.as_bytes(), true),
        ("OEBPS/styles.css", styles_css.as_bytes(), true),
    ];
    if has_title_page {
        entries.push(("OEBPS/title.xhtml", title_html.as_bytes(), true));
    }
    entries.extend([
        ("OEBPS/script.xhtml", script_html.as_bytes(), true),
        ("OEBPS/nav.xhtml", nav_html.as_bytes(), true),
    ]);

    zip::pack(&entries)
}

fn write_novel_epub_body(doc: &Document, toc_entries: &mut Vec<(String, String)>) -> String {
    let mut out = String::new();
    let mut heading_index = 0usize;
    let mut first_printed_paragraph = true;
    for paragraph in &doc.paragraphs {
        if paragraph.kind == Element::PageBreak {
            out.push_str("<div class=\"page-break\"/>\n");
            continue;
        }
        if !paragraph.kind.is_printed() {
            continue;
        }
        let name = doc.element_name(paragraph);
        let format = doc.element_format_ref(paragraph);
        let style = doc.paragraph_style(paragraph);
        let runs = crate::export_style_runs(doc, paragraph, style);
        let content = runs
            .iter()
            .map(|(text, style)| {
                if format.uppercase {
                    styled_html_text(&text.to_uppercase(), *style)
                } else {
                    styled_html_text(text, *style)
                }
            })
            .collect::<String>()
            .replace('\n', "<br/>\n");
        let class = epub_novel_class(name);
        let mut inline_style = format!(
            "font-size:{:.1}pt;text-align:{};margin-top:{:.2}pt;",
            format.font_size,
            epub_alignment_css(format.alignment),
            if name == "Chapter Title" {
                130.0
            } else {
                format.space_before.max(0.0) * format.font_size
            }
        );
        if format.first_line_indent > 0.0 {
            inline_style.push_str(&format!(
                "text-indent:{:.2}em;",
                format.first_line_indent * 6.0
            ));
        }
        if format.start_new_page && !first_printed_paragraph {
            inline_style.push_str("page-break-before:always;break-before:page;");
        }
        first_printed_paragraph = false;
        match name {
            "Chapter Title" | "Part Heading" => {
                heading_index += 1;
                let id = format!("chapter-{heading_index}");
                let (label, subtitle) = doc.chapter_heading_parts(&paragraph.text);
                if name == "Chapter Title"
                    && subtitle.is_some()
                    && paragraph.style_ranges.is_empty()
                    && !scrupulous_studio_doc::emphasis::may_contain(&paragraph.text)
                {
                    let label = styled_html_text(&label.to_uppercase(), style);
                    out.push_str(&format!(
                        "<h1 id=\"{id}\" class=\"{class}\" style=\"{inline_style}\">{label}</h1>\n"
                    ));
                    if let Some(subtitle) = subtitle {
                        out.push_str(&format!(
                            "<h2 class=\"chapter-subtitle\">{}</h2>\n",
                            styled_html_text(subtitle, Default::default())
                        ));
                    }
                } else {
                    out.push_str(&format!(
                        "<h1 id=\"{id}\" class=\"{class}\" style=\"{inline_style}\">{content}</h1>\n"
                    ));
                }
                toc_entries.push((id, runs.iter().map(|(text, _)| text.as_str()).collect()));
            }
            "Chapter Subtitle" => out.push_str(&format!(
                "<h2 class=\"{class}\" style=\"{inline_style}\">{content}</h2>\n"
            )),
            "Block Quote" | "Epigraph" => out.push_str(&format!(
                "<blockquote class=\"{class}\" style=\"{inline_style}\">{content}</blockquote>\n"
            )),
            _ => out.push_str(&format!(
                "<p class=\"{class}\" style=\"{inline_style}\">{content}</p>\n"
            )),
        }
    }
    out
}

fn epub_novel_class(name: &str) -> &'static str {
    match name {
        "Chapter Title" => "chapter-title",
        "Part Heading" => "part-heading",
        "Chapter Subtitle" => "chapter-subtitle",
        "First Paragraph" => "first-paragraph",
        "Body Text" => "body-text",
        "Poetry / Verse" => "poetry",
        "Flush Paragraph" => "flush-paragraph",
        "Block Quote" => "block-quote",
        "Epigraph" => "epigraph",
        "Attribution" => "attribution",
        "Scene Break" => "scene-break",
        _ => "body-text",
    }
}

fn epub_alignment_class(alignment: TitleAlignment) -> &'static str {
    match alignment {
        TitleAlignment::Left => "align-left",
        TitleAlignment::Center => "align-center",
        TitleAlignment::Right => "align-right",
        TitleAlignment::Justify => "align-justify",
    }
}

fn epub_alignment_css(alignment: TitleAlignment) -> &'static str {
    match alignment {
        TitleAlignment::Left => "left",
        TitleAlignment::Center => "center",
        TitleAlignment::Right => "right",
        TitleAlignment::Justify => "justify",
    }
}

fn has_title_page_content(doc: &Document) -> bool {
    TitleField::ALL
        .iter()
        .any(|field| !doc.title_page.text(*field).trim().is_empty())
}
