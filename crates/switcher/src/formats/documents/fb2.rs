//! FictionBook 2 (FB2) XML import and export.
use crate::{Error, Result, xml_escape};
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use scrupulous_studio_doc::{Document, Element, Paragraph, TextStyle};

const FICTIONBOOK_NAMESPACE: &str = "http://www.gribuser.ru/xml/fictionbook/2.0";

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
    Error::Invalid(format!("Invalid FictionBook document: {message}"))
}

fn start_node(event: &BytesStart<'_>) -> Result<XmlNode> {
    let name = event.name().as_ref().to_owned();
    let mut attrs = Vec::new();
    for attr in event.attributes() {
        let attr = attr.map_err(invalid)?;
        let key = attr.key.as_ref().to_owned();
        let value = crate::html::decode_html_entities(attr.value.as_ref());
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

fn decode_xml(bytes: &[u8]) -> String {
    let bytes = if bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
        &bytes[3..]
    } else {
        bytes
    };
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_owned();
    }

    // FB2 files commonly use Windows-1251. Honor an XML declaration before
    // falling back to the application's existing Windows-1252 text decoder.
    let declaration = String::from_utf8_lossy(&bytes[..bytes.len().min(256)]).to_ascii_lowercase();
    if let Some(position) = declaration.find("encoding") {
        let remainder = &declaration[position + "encoding".len()..];
        if let Some(equals) = remainder.find('=') {
            let value = remainder[equals + 1..].trim_start();
            if let Some(quote) = value.chars().next().filter(|ch| *ch == '\'' || *ch == '"') {
                if let Some(end) = value[quote.len_utf8()..].find(quote) {
                    let label = &value[quote.len_utf8()..quote.len_utf8() + end];
                    if let Some(encoding) = encoding_rs::Encoding::for_label(label.as_bytes()) {
                        let (text, _, _) = encoding.decode(bytes);
                        return text.into_owned();
                    }
                }
            }
        }
    }
    crate::decode_text(bytes)
}

fn parse_xml(bytes: &[u8]) -> Result<XmlNode> {
    if bytes.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
        return Err(invalid("file exceeds 16 MiB"));
    }
    let xml = decode_xml(bytes);
    let mut reader = Reader::from_str(&xml);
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
                if node.name.as_str() != event.name().as_ref() {
                    return Err(invalid("mismatched closing tag"));
                }
                append_node(&mut stack, &mut root, node)?;
            }
            Event::Text(event) => {
                let raw = event.xml_content(quick_xml::XmlVersion::Implicit1_0);
                let text = crate::html::decode_html_entities(&raw);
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
                        .map(str::to_owned)
                        .or_else(|| {
                            crate::html::decode_named_entity(&name, true).map(|ch| ch.to_string())
                        })
                        .unwrap_or_else(|| format!("&{name};"))
                };
                stack
                    .last_mut()
                    .ok_or_else(|| invalid("entity outside the root element"))?
                    .children
                    .push(XmlChild::Text(text));
            }
            Event::DocType(_) => return Err(invalid("DOCTYPE declarations are not supported")),
            Event::Eof => break,
            _ => {}
        }
    }
    if !stack.is_empty() {
        return Err(invalid("unclosed XML element"));
    }
    root.ok_or_else(|| invalid("missing XML root element"))
}

fn normalized_text(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn child_text(parent: &XmlNode, name: &str) -> Option<String> {
    parent
        .child(name)
        .map(|node| normalized_text(&node.text_content()))
        .filter(|text| !text.is_empty())
}

fn author_name(author: &XmlNode) -> Option<String> {
    if let Some(nickname) = child_text(author, "nickname") {
        return Some(nickname);
    }
    let parts = ["first-name", "middle-name", "last-name"]
        .into_iter()
        .filter_map(|field| child_text(author, field))
        .collect::<Vec<_>>();
    (!parts.is_empty()).then(|| parts.join(" "))
}

fn collect_style_runs(node: &XmlNode, mut style: TextStyle, runs: &mut Vec<(String, TextStyle)>) {
    match XmlNode::local_name(&node.name) {
        "strong" => style.bold = true,
        "emphasis" => style.italic = true,
        "strikethrough" => style.strikethrough = true,
        "style" if node.attr("name") == Some("underline") => style.underline = true,
        _ => {}
    }
    for child in &node.children {
        match child {
            XmlChild::Text(text) => runs.push((text.clone(), style)),
            XmlChild::Element(node) => collect_style_runs(node, style, runs),
        }
    }
}

fn paragraph_style(node: &XmlNode) -> TextStyle {
    let mut runs = Vec::new();
    collect_style_runs(node, TextStyle::default(), &mut runs);
    let visible = runs
        .iter()
        .filter(|(text, _)| !text.trim().is_empty())
        .collect::<Vec<_>>();
    if visible.is_empty() {
        return TextStyle::default();
    }
    TextStyle {
        bold: visible.iter().all(|(_, style)| style.bold),
        italic: visible.iter().all(|(_, style)| style.italic),
        underline: visible.iter().all(|(_, style)| style.underline),
        strikethrough: visible.iter().all(|(_, style)| style.strikethrough),
        highlight: false,
    }
}

struct ReadState {
    first_body_paragraph: bool,
}

fn push_paragraph(
    document: &mut Document,
    state: &mut ReadState,
    definition_name: &str,
    text: String,
    style: TextStyle,
    body_text: bool,
) -> Result<()> {
    let text = normalized_text(&text);
    if text.is_empty() && definition_name != "Scene Break" {
        return Ok(());
    }
    let definition_name = if body_text && state.first_body_paragraph {
        state.first_body_paragraph = false;
        "First Paragraph"
    } else {
        definition_name
    };
    if definition_name == "Chapter Title" || definition_name == "Part Heading" {
        state.first_body_paragraph = true;
    }
    let element = document
        .element_definitions
        .iter()
        .find(|definition| definition.name == definition_name)
        .map(|definition| definition.kind())
        .ok_or_else(|| {
            invalid(format!(
                "novel paragraph style {definition_name} is unavailable"
            ))
        })?;
    let id = document.allocate_id()?;
    let mut paragraph = Paragraph::new(id, element, text);
    paragraph.definition = Some(definition_name.into());
    paragraph.style = style;
    document.paragraphs.push(paragraph);
    if document.paragraphs.len() > scrupulous_studio_doc::MAX_PARAGRAPHS {
        return Err(invalid("book contains more than 50,000 paragraphs"));
    }
    Ok(())
}

fn push_block_children(
    document: &mut Document,
    state: &mut ReadState,
    node: &XmlNode,
    definition: &str,
    body_text: bool,
) -> Result<()> {
    for paragraph in node.children_named("p") {
        push_paragraph(
            document,
            state,
            definition,
            paragraph.text_content(),
            paragraph_style(paragraph),
            body_text,
        )?;
    }
    Ok(())
}

fn read_poem(document: &mut Document, state: &mut ReadState, poem: &XmlNode) -> Result<()> {
    let stanzas = poem.children_named("stanza").collect::<Vec<_>>();
    for (index, stanza) in stanzas.iter().enumerate() {
        for verse in stanza.children_named("v") {
            push_paragraph(
                document,
                state,
                "Poetry / Verse",
                verse.text_content(),
                paragraph_style(verse),
                false,
            )?;
        }
        if index + 1 < stanzas.len() && stanza.children_named("v").next().is_some() {
            push_paragraph(
                document,
                state,
                "Scene Break",
                String::new(),
                TextStyle::default(),
                false,
            )?;
        }
    }
    Ok(())
}

fn read_section(document: &mut Document, state: &mut ReadState, section: &XmlNode) -> Result<()> {
    for child in &section.children {
        let XmlChild::Element(child) = child else {
            continue;
        };
        match XmlNode::local_name(&child.name) {
            "title" => {
                let mut paragraphs = child.children_named("p").peekable();
                if let Some(heading) = paragraphs.next() {
                    push_paragraph(
                        document,
                        state,
                        "Chapter Title",
                        heading.text_content(),
                        paragraph_style(heading),
                        false,
                    )?;
                    for extra in paragraphs {
                        push_paragraph(
                            document,
                            state,
                            "Chapter Subtitle",
                            extra.text_content(),
                            paragraph_style(extra),
                            false,
                        )?;
                    }
                }
            }
            "subtitle" => push_paragraph(
                document,
                state,
                "Chapter Subtitle",
                child.text_content(),
                paragraph_style(child),
                false,
            )?,
            "p" => push_paragraph(
                document,
                state,
                "Body Text",
                child.text_content(),
                paragraph_style(child),
                true,
            )?,
            "poem" => read_poem(document, state, child)?,
            "epigraph" => {
                push_block_children(document, state, child, "Epigraph", false)?;
                for attribution in child.children_named("text-author") {
                    push_paragraph(
                        document,
                        state,
                        "Attribution",
                        attribution.text_content(),
                        paragraph_style(attribution),
                        false,
                    )?;
                }
            }
            "cite" => push_block_children(document, state, child, "Block Quote", false)?,
            "text-author" => push_paragraph(
                document,
                state,
                "Attribution",
                child.text_content(),
                paragraph_style(child),
                false,
            )?,
            "empty-line" => push_paragraph(
                document,
                state,
                "Scene Break",
                String::new(),
                TextStyle::default(),
                false,
            )?,
            "section" => read_section(document, state, child)?,
            "image" | "table" => {}
            _ => {}
        }
    }
    Ok(())
}

/// Reads the main body of a FictionBook document into a Novel. Embedded images and footnotes are skipped.
pub fn read(bytes: &[u8]) -> Result<Document> {
    let root = parse_xml(bytes)?;
    if XmlNode::local_name(&root.name) != "FictionBook" {
        return Err(invalid("root element is not FictionBook"));
    }
    let description = root
        .child("description")
        .ok_or_else(|| invalid("description metadata is missing"))?;
    let title_info = description
        .child("title-info")
        .ok_or_else(|| invalid("title-info metadata is missing"))?;

    let mut document = Document::new_novel();
    document.paragraphs.clear();
    if let Some(title) = child_text(title_info, "book-title") {
        document.title_page.title = title;
    }
    if let Some(author) = title_info.children_named("author").find_map(author_name) {
        document.title_page.author = author;
        document.title_page.credit = "By".into();
    }
    document.language = child_text(title_info, "lang");

    let mut state = ReadState {
        first_body_paragraph: true,
    };
    // FictionBook can contain separate note/comment bodies. Only the first ordinary body is
    // reading text; importing auxiliary bodies as prose would duplicate editorial material.
    let mut found_main_body = false;
    for body in root.children_named("body") {
        if body
            .attr("name")
            .is_some_and(|name| name == "notes" || name == "comments")
        {
            continue;
        }
        found_main_body = true;
        for child in &body.children {
            if let XmlChild::Element(section) = child
                && XmlNode::local_name(&section.name) == "section"
            {
                read_section(&mut document, &mut state, section)?;
            }
        }
        break;
    }
    if !found_main_body {
        return Err(invalid("main body is missing"));
    }
    if document.paragraphs.is_empty() {
        return Err(invalid("no readable text was found in the main body"));
    }
    document.validate()?;
    Ok(document)
}

fn styled_xml(text: &str, style: TextStyle) -> String {
    let mut content = xml_escape(text);
    for (enabled, open, close) in [
        (style.bold, "<strong>", "</strong>"),
        (style.italic, "<emphasis>", "</emphasis>"),
        (style.underline, "<style name=\"underline\">", "</style>"),
        (style.strikethrough, "<strikethrough>", "</strikethrough>"),
    ] {
        if enabled {
            content = format!("{open}{content}{close}");
        }
    }
    content
}

fn current_utc_date() -> String {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        / 86_400;
    let (year, month, day) = crate::utc_date_parts(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// Writes an XML FictionBook 2 document with title metadata and a reflowable text body.
pub fn write(document: &Document) -> Result<Vec<u8>> {
    document.validate()?;
    let title = if document.title_page.title.trim().is_empty() {
        if document.kind.is_novel() {
            "Novel"
        } else {
            "Screenplay"
        }
    } else {
        document.title_page.title.trim()
    };
    let author = if document.title_page.author.trim().is_empty() {
        "Unknown"
    } else {
        document.title_page.author.trim()
    };
    let language = document
        .language
        .as_deref()
        .filter(|language| !language.trim().is_empty())
        .unwrap_or("en");
    let date = current_utc_date();
    let id = uuid::Uuid::new_v4();

    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(&format!(
        "<FictionBook xmlns=\"{FICTIONBOOK_NAMESPACE}\" xmlns:l=\"http://www.w3.org/1999/xlink\">\n"
    ));
    out.push_str("  <description>\n    <title-info>\n      <genre>unrecognised</genre>\n");
    out.push_str(&format!(
        "      <author><nickname>{}</nickname></author>\n      <book-title>{}</book-title>\n      <lang>{}</lang>\n",
        xml_escape(author),
        xml_escape(title),
        xml_escape(language.trim()),
    ));
    out.push_str("    </title-info>\n    <document-info>\n");
    out.push_str("      <author><nickname>Scrupulous</nickname></author>\n      <program-used>Scrupulous</program-used>\n");
    out.push_str(&format!(
        "      <date value=\"{date}\">{date}</date>\n      <id>{id}</id>\n      <version>1.0</version>\n"
    ));
    out.push_str("    </document-info>\n  </description>\n  <body>\n");

    // FB2 organizes prose into nested sections and poems rather than screenplay paragraphs;
    // headings and novel chapter definitions become section boundaries in this writer.
    let mut section_open = false;
    let mut has_content = false;
    let mut poem_open = false;
    let mut stanza_open = false;
    let close_poem = |out: &mut String, poem_open: &mut bool, stanza_open: &mut bool| {
        if *stanza_open {
            out.push_str("        </stanza>\n");
            *stanza_open = false;
        }
        if *poem_open {
            out.push_str("      </poem>\n");
            *poem_open = false;
        }
    };

    for paragraph in &document.paragraphs {
        if paragraph.kind == Element::PageBreak {
            close_poem(&mut out, &mut poem_open, &mut stanza_open);
            if !section_open {
                out.push_str("    <section>\n");
                section_open = true;
            }
            out.push_str("      <empty-line/>\n");
            has_content = true;
            continue;
        }
        if !paragraph.kind.is_printed()
            && !matches!(paragraph.kind, Element::Section | Element::Synopsis)
        {
            continue;
        }
        let definition = paragraph.definition.as_deref().unwrap_or_default();
        if matches!(definition, "Chapter Title" | "Part Heading")
            || paragraph.kind == Element::SceneHeading
            || paragraph.kind == Element::Section
        {
            close_poem(&mut out, &mut poem_open, &mut stanza_open);
            if section_open {
                out.push_str("    </section>\n");
            }
            out.push_str("    <section>\n      <title><p>");
            for (text, style) in crate::export_style_runs(document, paragraph, paragraph.style) {
                out.push_str(&styled_xml(&text, style));
            }
            out.push_str("</p></title>\n");
            section_open = true;
            has_content = true;
            continue;
        }

        if !section_open {
            out.push_str("    <section>\n");
            section_open = true;
        }
        let text = crate::export_style_runs(document, paragraph, paragraph.style)
            .into_iter()
            .map(|(text, style)| styled_xml(&text, style))
            .collect::<String>();
        if definition == "Scene Break" && paragraph.text.trim().is_empty() && poem_open {
            if stanza_open {
                out.push_str("        </stanza>\n");
                stanza_open = false;
            }
            has_content = true;
            continue;
        }
        if definition == "Chapter Subtitle" {
            close_poem(&mut out, &mut poem_open, &mut stanza_open);
            out.push_str(&format!("      <subtitle>{text}</subtitle>\n"));
        } else if definition == "Poetry / Verse" {
            if !poem_open {
                out.push_str("      <poem>\n");
                poem_open = true;
            }
            if !stanza_open {
                out.push_str("        <stanza>\n");
                stanza_open = true;
            }
            out.push_str(&format!("          <v>{text}</v>\n"));
        } else {
            close_poem(&mut out, &mut poem_open, &mut stanza_open);
            match definition {
                "Block Quote" => out.push_str(&format!("      <cite><p>{text}</p></cite>\n")),
                "Epigraph" => out.push_str(&format!("      <epigraph><p>{text}</p></epigraph>\n")),
                "Scene Break" if paragraph.text.trim().is_empty() => {
                    out.push_str("      <empty-line/>\n")
                }
                _ => out.push_str(&format!("      <p>{text}</p>\n")),
            }
        }
        has_content = true;
    }
    close_poem(&mut out, &mut poem_open, &mut stanza_open);
    if !section_open {
        out.push_str("    <section><p/></section>\n");
    } else {
        if !has_content {
            out.push_str("      <p/>\n");
        }
        out.push_str("    </section>\n");
    }
    out.push_str("  </body>\n</FictionBook>\n");
    Ok(out.into_bytes())
}
