//! DITA topic and map import/export.
use crate::{Error, Result, decode_text, xml_escape};
use quick_xml::{
    Reader, XmlVersion,
    events::{BytesStart, Event},
};
use scrupulous_studio_doc::{Document, DocumentKind, Element, Paragraph, TextStyle, TitleField};

const MAX_XML_NODES: usize = 500_000;
const MAX_XML_DEPTH: usize = 64;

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
    fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find_map(|child| match child {
            Child::Element(node) if node.name == name => Some(node),
            _ => None,
        })
    }

    fn children_named<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> + 'a {
        self.children.iter().filter_map(move |child| match child {
            Child::Element(node) if node.name == name => Some(node),
            _ => None,
        })
    }

    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    fn text(&self) -> String {
        let mut output = String::new();
        append_text(self, &mut output);
        output
    }
}

fn local_name(name: &str) -> String {
    name.rsplit(':').next().unwrap_or(name).to_ascii_lowercase()
}

fn invalid(message: impl std::fmt::Display) -> Error {
    Error::Invalid(format!("Invalid DITA document: {message}"))
}

fn xml_node(event: &BytesStart<'_>) -> Result<Node> {
    let mut attrs = Vec::new();
    for attr in event.attributes() {
        let attr = attr.map_err(invalid)?;
        attrs.push((
            local_name(attr.key.as_ref()),
            attr.normalized_value(XmlVersion::Implicit1_0)
                .map_err(invalid)?
                .into_owned(),
        ));
    }
    Ok(Node {
        name: local_name(event.name().as_ref()),
        attrs,
        children: Vec::new(),
    })
}

fn attach(stack: &mut [Node], root: &mut Option<Node>, node: Node) -> Result<()> {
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
    let mut stack = Vec::new();
    let mut root = None;
    let mut count = 0usize;
    loop {
        match reader.read_event().map_err(invalid)? {
            Event::Start(event) => {
                count += 1;
                if count > MAX_XML_NODES || stack.len() >= MAX_XML_DEPTH {
                    return Err(invalid("XML structure limit exceeded"));
                }
                stack.push(xml_node(&event)?);
            }
            Event::Empty(event) => {
                count += 1;
                if count > MAX_XML_NODES || stack.len() >= MAX_XML_DEPTH {
                    return Err(invalid("XML structure limit exceeded"));
                }
                attach(&mut stack, &mut root, xml_node(&event)?)?;
            }
            Event::End(event) => {
                let node = stack
                    .pop()
                    .ok_or_else(|| invalid("unexpected closing tag"))?;
                if node.name != local_name(event.name().as_ref()) {
                    return Err(invalid("mismatched closing tag"));
                }
                attach(&mut stack, &mut root, node)?;
            }
            Event::Text(event) => {
                let text = event.xml_content(XmlVersion::Implicit1_0).into_owned();
                if let Some(parent) = stack.last_mut() {
                    parent.children.push(Child::Text(text));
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
                    .push(Child::Text(text));
            }
            Event::GeneralRef(event) => {
                let name = event.as_ref();
                let text = if let Some(character) = event.resolve_char_ref().map_err(invalid)? {
                    character.to_string()
                } else if let Some(character) = quick_xml::escape::resolve_predefined_entity(name) {
                    character.into()
                } else {
                    match name {
                        "nbsp" => "\u{00a0}".into(),
                        "copy" => "©".into(),
                        "reg" => "®".into(),
                        "ndash" => "–".into(),
                        "mdash" => "—".into(),
                        "hellip" => "…".into(),
                        "lsquo" => "‘".into(),
                        "rsquo" => "’".into(),
                        "ldquo" => "“".into(),
                        "rdquo" => "”".into(),
                        _ => format!("&{name};"),
                    }
                };
                stack
                    .last_mut()
                    .ok_or_else(|| invalid("entity outside root"))?
                    .children
                    .push(Child::Text(text));
            }
            Event::DocType(_) => {
                // DITA commonly declares a public DTD. The importer reads only the XML payload
                // and never resolves external identifiers or custom entities.
            }
            Event::Comment(_) | Event::PI(_) | Event::Decl(_) => {}
            Event::Eof => break,
        }
    }
    if !stack.is_empty() {
        return Err(invalid("incomplete XML document"));
    }
    root.ok_or_else(|| invalid("missing root element"))
}

fn append_text(node: &Node, output: &mut String) {
    for child in &node.children {
        match child {
            Child::Text(text) => output.push_str(text),
            Child::Element(child) => match child.name.as_str() {
                "br" | "linebreak" => output.push('\n'),
                "ph" if child
                    .attr("outputclass")
                    .unwrap_or_default()
                    .split_whitespace()
                    .any(|class| class == "scriptcraft-line-break") =>
                {
                    output.push('\n')
                }
                "tab" => output.push('\t'),
                "image" | "data" => {}
                _ => append_text(child, output),
            },
        }
    }
}

fn has_style(node: &Node, names: &[&str]) -> bool {
    if names.contains(&node.name.as_str()) {
        return true;
    }
    if node.name == "ph" {
        let class = node
            .attr("outputclass")
            .unwrap_or_default()
            .to_ascii_lowercase();
        if names
            .iter()
            .any(|name| class.split_whitespace().any(|part| part == *name))
        {
            return true;
        }
    }
    node.children.iter().any(|child| match child {
        Child::Element(child) => has_style(child, names),
        Child::Text(_) => false,
    })
}

fn inline_style(node: &Node) -> TextStyle {
    TextStyle {
        bold: has_style(node, &["b", "strong"]),
        italic: has_style(node, &["i", "em", "cite"]),
        underline: has_style(node, &["u"]),
        strikethrough: has_style(node, &["strike", "s", "strikethrough"]),
        highlight: false,
    }
}

fn paragraph(doc: &mut Document, element: Element, text: String, style: TextStyle) -> Result<()> {
    let text = text.trim().to_owned();
    if text.is_empty() && element != Element::PageBreak {
        return Ok(());
    }
    let mut paragraph = Paragraph::new(doc.allocate_id()?, element, text);
    paragraph.style = style;
    doc.paragraphs.push(paragraph);
    if doc.paragraphs.len() > scrupulous_studio_doc::MAX_PARAGRAPHS {
        return Err(invalid("document contains more than 50,000 paragraphs"));
    }
    Ok(())
}

fn custom_element(outputclass: &str) -> Option<(Element, Option<&'static str>)> {
    let normalized = outputclass
        .split_whitespace()
        .map(|class| class.trim().to_ascii_lowercase().replace(['_', ' '], "-"))
        .collect::<Vec<_>>();
    for class in normalized {
        let class = class.strip_prefix("scriptcraft-").unwrap_or(&class);
        let element = match class {
            "scene-heading" | "scene" | "slugline" => Element::SceneHeading,
            "action" | "description" | "body-text" | "first-paragraph" | "flush-paragraph" => {
                Element::Action
            }
            "character" => Element::Character,
            "dialogue" => Element::Dialogue,
            "parenthetical" => Element::Parenthetical,
            "transition" => Element::Transition,
            "shot" => Element::Shot,
            "general" => Element::General,
            "centered" | "center" | "scene-break" | "dedication" | "the-end" => Element::Centered,
            "lyrics" | "poetry" | "poetry-verse" => Element::Lyrics,
            "section" | "outline-1" | "outline-2" | "outline-3" | "outline-4" | "chapter-title"
            | "part-heading" | "chapter-subtitle" => Element::Section,
            "epigraph" | "attribution" | "note" => Element::General,
            "block-quote" => Element::Action,
            "synopsis" | "outline-body" => Element::Synopsis,
            "page-break" => Element::PageBreak,
            _ => continue,
        };
        let novel_name = match class {
            "chapter-title" => Some("Chapter Title"),
            "part-heading" => Some("Part Heading"),
            "chapter-subtitle" => Some("Chapter Subtitle"),
            "first-paragraph" => Some("First Paragraph"),
            "body-text" => Some("Body Text"),
            "flush-paragraph" => Some("Flush Paragraph"),
            "poetry" | "poetry-verse" => Some("Poetry / Verse"),
            "scene-break" => Some("Scene Break"),
            "block-quote" => Some("Block Quote"),
            "epigraph" => Some("Epigraph"),
            "attribution" => Some("Attribution"),
            "dedication" => Some("Dedication"),
            "the-end" => Some("The End"),
            "note" => Some("Note"),
            _ => None,
        };
        return Some((element, novel_name));
    }
    None
}

fn push_block(doc: &mut Document, node: &Node, fallback: Element) -> Result<()> {
    let outputclass = node.attr("outputclass").unwrap_or_default();
    let (mut kind, novel_name) = custom_element(outputclass).unwrap_or((fallback, None));
    if node.name == "note" && novel_name.is_none() {
        kind = Element::Action;
    }
    if node.name == "note" && custom_element(outputclass).is_none() {
        let text = node.text();
        return paragraph(
            doc,
            kind,
            format!("Note: {}", text.trim()),
            inline_style(node),
        );
    }
    let mut text = node.text();
    let scene_number = node.children.iter().find_map(|child| match child {
        Child::Element(child)
            if child.name == "ph"
                && child
                    .attr("outputclass")
                    .unwrap_or_default()
                    .split_whitespace()
                    .any(|class| class == "scriptcraft-scene-number") =>
        {
            Some(child.text().trim().to_owned())
        }
        _ => None,
    });
    if let Some(number) = scene_number.as_deref().filter(|number| !number.is_empty())
        && let Some(body) = text.strip_prefix(number)
    {
        text = body.trim_start().to_owned();
    }
    if let Some(name) = novel_name {
        if doc.kind != DocumentKind::Novel {
            doc.kind = DocumentKind::Novel;
            doc.element_definitions = scrupulous_studio_doc::novel_elements();
        }
        if let Some(definition_kind) = doc
            .element_definitions
            .iter()
            .find(|definition| definition.name == name)
            .map(|definition| definition.kind())
        {
            let mut paragraph = Paragraph::new(doc.allocate_id()?, definition_kind, text.trim());
            paragraph.definition = Some(name.into());
            paragraph.style = inline_style(node);
            doc.paragraphs.push(paragraph);
            if doc.paragraphs.len() > scrupulous_studio_doc::MAX_PARAGRAPHS {
                return Err(invalid("document contains more than 50,000 paragraphs"));
            }
            return Ok(());
        }
    }
    let mut paragraph = Paragraph::new(doc.allocate_id()?, kind, text.trim());
    paragraph.style = inline_style(node);
    paragraph.scene_number = scene_number;
    if paragraph.text.is_empty() && kind != Element::PageBreak {
        return Ok(());
    }
    doc.paragraphs.push(paragraph);
    if doc.paragraphs.len() > scrupulous_studio_doc::MAX_PARAGRAPHS {
        return Err(invalid("document contains more than 50,000 paragraphs"));
    }
    Ok(())
}

fn walk_body(doc: &mut Document, node: &Node) -> Result<()> {
    for child in node.children.iter().filter_map(|child| match child {
        Child::Element(node) => Some(node),
        Child::Text(_) => None,
    }) {
        walk_node(doc, child)?;
    }
    Ok(())
}

fn walk_node(doc: &mut Document, node: &Node) -> Result<()> {
    match node.name.as_str() {
        "title" | "shortdesc" | "prolog" | "metadata" | "author" | "critdates" => {}
        "p" | "note" | "codeblock" | "pre" => push_block(doc, node, Element::Action)?,
        "section" | "example" | "sectiondiv" => {
            if let Some(title) = node.child("title") {
                let (kind, novel_name) =
                    custom_element(node.attr("outputclass").unwrap_or_default())
                        .unwrap_or((Element::Section, None));
                if novel_name.is_some() {
                    let wrapper = Node {
                        name: "p".into(),
                        attrs: node.attrs.clone(),
                        children: vec![Child::Text(title.text())],
                    };
                    push_block(doc, &wrapper, kind)?;
                } else {
                    paragraph(doc, kind, title.text(), inline_style(title))?;
                }
            }
            for nested in node.children.iter().filter_map(|child| match child {
                Child::Element(node) if node.name != "title" => Some(node),
                _ => None,
            }) {
                walk_node(doc, nested)?;
            }
        }
        "ul" | "ol" => collect_list_items(doc, node, node.name == "ol", 0)?,
        "steps" | "steps-unordered" | "substeps" => {
            collect_task_steps(doc, node, node.name != "steps-unordered", 0)?;
        }
        "step" => {
            if let Some(command) = node.child("cmd") {
                push_block(doc, command, Element::Action)?;
            }
            for nested in node.children.iter().filter_map(|child| match child {
                Child::Element(node) if node.name != "cmd" => Some(node),
                _ => None,
            }) {
                walk_node(doc, nested)?;
            }
        }
        "cmd" => push_block(doc, node, Element::Action)?,
        "table" | "simpletable" => collect_table_rows(doc, node)?,
        "fig" => {
            if let Some(title) = node.child("title") {
                paragraph(doc, Element::Section, title.text(), TextStyle::default())?;
            }
            for nested in node.children.iter().filter_map(|child| match child {
                Child::Element(node) if node.name != "title" => Some(node),
                _ => None,
            }) {
                walk_node(doc, nested)?;
            }
        }
        "body" | "conbody" | "taskbody" | "refbody" | "abstract" | "li" => walk_body(doc, node)?,
        "ph" | "b" | "i" | "u" | "em" | "strong" | "codeph" | "xref" | "term" => {}
        _ => {
            if is_block_node(&node.name) {
                push_block(doc, node, Element::Action)?;
            } else {
                walk_body(doc, node)?;
            }
        }
    }
    Ok(())
}

fn is_block_node(name: &str) -> bool {
    matches!(
        name,
        "p" | "note"
            | "codeblock"
            | "pre"
            | "section"
            | "example"
            | "ul"
            | "ol"
            | "table"
            | "simpletable"
    )
}

fn collect_list_items(doc: &mut Document, list: &Node, ordered: bool, depth: usize) -> Result<()> {
    if depth >= 8 {
        return Err(invalid("list nesting limit exceeded"));
    }
    for (index, item) in list.children_named("li").enumerate() {
        let mut flattened = String::new();
        for child in &item.children {
            match child {
                Child::Text(text) => flattened.push_str(text),
                Child::Element(node) if !matches!(node.name.as_str(), "ul" | "ol") => {
                    append_text(node, &mut flattened)
                }
                _ => {}
            }
        }
        if !flattened.trim().is_empty() {
            let prefix = if ordered {
                format!("{}. ", index + 1)
            } else {
                "• ".to_owned()
            };
            paragraph(
                doc,
                Element::Action,
                format!("{prefix}{}", flattened.trim()),
                inline_style(item),
            )?;
        }
        for nested in item.children.iter().filter_map(|child| match child {
            Child::Element(node) if node.name == "ul" || node.name == "ol" => Some(node),
            _ => None,
        }) {
            collect_list_items(doc, nested, nested.name == "ol", depth + 1)?;
        }
    }
    Ok(())
}

fn collect_task_steps(doc: &mut Document, list: &Node, ordered: bool, depth: usize) -> Result<()> {
    if depth >= 8 {
        return Err(invalid("task-step nesting limit exceeded"));
    }
    for (index, step) in list
        .children
        .iter()
        .filter_map(|child| match child {
            Child::Element(node) if matches!(node.name.as_str(), "step" | "substep") => Some(node),
            _ => None,
        })
        .enumerate()
    {
        if let Some(command) = step.child("cmd") {
            let prefix = if ordered {
                format!("{}. ", index + 1)
            } else {
                "• ".to_owned()
            };
            paragraph(
                doc,
                Element::Action,
                format!("{prefix}{}", command.text().trim()),
                inline_style(command),
            )?;
        }
        for nested in step.children.iter().filter_map(|child| match child {
            Child::Element(node)
                if matches!(node.name.as_str(), "substeps" | "steps-unordered") =>
            {
                Some(node)
            }
            Child::Element(node) if node.name != "cmd" => Some(node),
            _ => None,
        }) {
            if matches!(nested.name.as_str(), "substeps" | "steps-unordered") {
                collect_task_steps(doc, nested, nested.name != "steps-unordered", depth + 1)?;
            } else {
                walk_node(doc, nested)?;
            }
        }
    }
    Ok(())
}

fn collect_table_rows(doc: &mut Document, node: &Node) -> Result<()> {
    for row in node.children.iter().filter_map(|child| match child {
        Child::Element(node) if matches!(node.name.as_str(), "row" | "strow") => Some(node),
        _ => None,
    }) {
        let cells = row
            .children
            .iter()
            .filter_map(|child| match child {
                Child::Element(node) if matches!(node.name.as_str(), "entry" | "stentry") => {
                    Some(node.text())
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        if !cells.is_empty() {
            paragraph(
                doc,
                Element::Action,
                cells.join(" | "),
                TextStyle::default(),
            )?;
        }
    }
    Ok(())
}

fn map_topicrefs(doc: &mut Document, node: &Node, depth: usize) -> Result<()> {
    if depth > 32 {
        return Err(invalid("map nesting limit exceeded"));
    }
    for child in node.children.iter().filter_map(|child| match child {
        Child::Element(node) => Some(node),
        Child::Text(_) => None,
    }) {
        if child.name != "topicref" {
            if matches!(child.name.as_str(), "topichead" | "topicgroup") {
                let title = child
                    .attr("navtitle")
                    .map(str::to_owned)
                    .or_else(|| {
                        child
                            .child("topicmeta")
                            .and_then(|meta| meta.child("navtitle"))
                            .map(Node::text)
                    })
                    .unwrap_or_default();
                if !title.trim().is_empty() {
                    paragraph(doc, Element::Section, title, TextStyle::default())?;
                }
            }
            if !matches!(
                child.name.as_str(),
                "topicmeta" | "navtitle" | "linktext" | "reltable"
            ) {
                map_topicrefs(doc, child, depth + 1)?;
            }
            continue;
        }
        // A DITA map normally points to separate topic files. This single-file importer
        // preserves each reference title as an outline entry and does not fetch linked topics.
        let topicref = child;
        let title = topicref
            .child("topicmeta")
            .and_then(|meta| meta.child("navtitle"))
            .map(Node::text)
            .or_else(|| topicref.attr("navtitle").map(str::to_owned))
            .or_else(|| {
                topicref
                    .child("topicmeta")
                    .and_then(|meta| meta.child("linktext"))
                    .map(Node::text)
            })
            .or_else(|| {
                topicref.attr("href").map(|href| {
                    let name = href.rsplit('/').next().unwrap_or(href);
                    name.split('#')
                        .next()
                        .unwrap_or(name)
                        .rsplit_once('.')
                        .map_or(name, |(stem, _)| stem)
                        .to_owned()
                })
            })
            .unwrap_or_default();
        if !title.trim().is_empty() {
            paragraph(doc, Element::Section, title, TextStyle::default())?;
        }
        map_topicrefs(doc, topicref, depth + 1)?;
    }
    Ok(())
}

pub fn looks_like_dita(xml: &str) -> bool {
    let mut reader = Reader::from_str(xml.trim_start_matches('\u{feff}').trim_start());
    loop {
        match reader.read_event() {
            Ok(Event::Start(root) | Event::Empty(root)) => {
                return matches!(
                    local_name(root.name().as_ref()).as_str(),
                    "topic"
                        | "concept"
                        | "task"
                        | "reference"
                        | "map"
                        | "bookmap"
                        | "glossentry"
                        | "dita"
                );
            }
            Ok(Event::Decl(_) | Event::Comment(_) | Event::PI(_) | Event::DocType(_)) => {}
            Ok(Event::Text(text)) if text.as_ref().trim().is_empty() => {}
            _ => return false,
        }
    }
}

pub fn read_bytes(bytes: &[u8]) -> Result<Document> {
    if bytes.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
        return Err(invalid("file exceeds 16 MiB"));
    }
    read(&decode_text(bytes))
}

pub fn read(xml: &str) -> Result<Document> {
    let root = parse_xml(xml)?;
    if !matches!(
        root.name.as_str(),
        "topic" | "concept" | "task" | "reference" | "map" | "bookmap" | "glossentry" | "dita"
    ) {
        return Err(invalid("expected a DITA topic or map root"));
    }
    let is_novel = root.name == "bookmap"
        || root
            .attr("outputclass")
            .unwrap_or_default()
            .split_whitespace()
            .any(|class| class == "scriptcraft-novel");
    let mut doc = if is_novel {
        Document::new_novel()
    } else {
        Document::default()
    };
    doc.paragraphs.clear();
    doc.title_page.title = root
        .child("title")
        .map(Node::text)
        .or_else(|| {
            root.child("booktitle")
                .and_then(|booktitle| booktitle.child("mainbooktitle"))
                .map(Node::text)
        })
        .or_else(|| root.child("glossterm").map(Node::text))
        .unwrap_or_default();
    if let Some(author) = root
        .child("prolog")
        .and_then(|prolog| prolog.child("author"))
        .or_else(|| {
            root.child("bookmeta")
                .and_then(|bookmeta| bookmeta.child("author"))
        })
    {
        doc.title_page.author = author.text();
    }
    if let Some(metadata) = root
        .child("prolog")
        .and_then(|prolog| prolog.child("metadata"))
        .or_else(|| {
            root.child("bookmeta")
                .and_then(|bookmeta| bookmeta.child("metadata"))
        })
    {
        for meta in metadata.children_named("othermeta") {
            if let Some(value) = meta.attr("content") {
                match meta
                    .attr("name")
                    .unwrap_or_default()
                    .to_ascii_lowercase()
                    .as_str()
                {
                    "credit" => doc.title_page.credit = value.into(),
                    "source" => doc.title_page.source = value.into(),
                    "draft-date" => doc.title_page.draft_date = value.into(),
                    "contact" => doc.title_page.contact = value.into(),
                    _ => {}
                }
            }
        }
    }
    if root.name == "map" || root.name == "bookmap" {
        map_topicrefs(&mut doc, &root, 0)?;
    } else if root.name == "dita" {
        for topic in root.children.iter().filter_map(|child| match child {
            Child::Element(node)
                if matches!(
                    node.name.as_str(),
                    "topic" | "concept" | "task" | "reference" | "glossentry"
                ) =>
            {
                Some(node)
            }
            _ => None,
        }) {
            if doc.title_page.title.trim().is_empty()
                && let Some(title) = topic.child("title")
            {
                doc.title_page.title = title.text();
            }
            if let Some(title) = topic.child("title") {
                paragraph(
                    &mut doc,
                    Element::Section,
                    title.text(),
                    inline_style(title),
                )?;
            }
            let body = topic
                .child("body")
                .or_else(|| topic.child("conbody"))
                .or_else(|| topic.child("taskbody"))
                .or_else(|| topic.child("refbody"))
                .or_else(|| topic.child("glossdef"));
            if let Some(body) = body {
                walk_body(&mut doc, body)?;
            }
        }
    } else {
        if let Some(shortdesc) = root.child("shortdesc") {
            paragraph(
                &mut doc,
                Element::Action,
                shortdesc.text(),
                inline_style(shortdesc),
            )?;
        }
        let body = root
            .child("body")
            .or_else(|| root.child("conbody"))
            .or_else(|| root.child("taskbody"))
            .or_else(|| root.child("refbody"))
            .or_else(|| root.child("glossdef"));
        if let Some(body) = body {
            walk_body(&mut doc, body)?;
        }
    }
    if doc.paragraphs.is_empty() && doc.title_page.title.trim().is_empty() {
        return Err(invalid("no readable topic content was found"));
    }
    doc.validate()?;
    Ok(doc)
}

fn outputclass(doc: &Document, paragraph: &Paragraph) -> String {
    let name = doc.element_name(paragraph);
    let mut class = String::from("scriptcraft-");
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            class.push(ch.to_ascii_lowercase());
        } else if !class.ends_with('-') {
            class.push('-');
        }
    }
    class.trim_end_matches('-').to_owned()
}

fn styled_content(text: &str, style: TextStyle) -> String {
    let mut content = xml_escape(text);
    if style.underline {
        content = format!("<u>{content}</u>");
    }
    if style.strikethrough {
        content = format!("<ph outputclass=\"strikethrough\">{content}</ph>");
    }
    if style.italic {
        content = format!("<i>{content}</i>");
    }
    if style.bold {
        content = format!("<b>{content}</b>");
    }
    content.replace('\n', "<ph outputclass=\"scriptcraft-line-break\"/>")
}

pub fn write(doc: &Document) -> String {
    let projected = crate::project_export_emphasis(doc);
    let doc = projected.as_ref();
    let title = if doc.title_page.title.trim().is_empty() {
        "Untitled"
    } else {
        doc.title_page.title.trim()
    };
    // outputclass carries document and paragraph role hints alongside standard DITA elements;
    // other DITA tools can ignore them while this importer can restore the Scrupulous roles.
    let root_class = if doc.kind.is_long_form() {
        "scriptcraft-novel"
    } else {
        "scriptcraft-screenplay"
    };
    let mut out = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE topic PUBLIC \"-//OASIS//DTD DITA Topic//EN\" \"topic.dtd\">\n",
    );
    out.push_str(&format!(
        "<topic id=\"scriptcraft-topic\" outputclass=\"{root_class}\" xml:lang=\"en\">\n"
    ));
    out.push_str(&format!("  <title>{}</title>\n", xml_escape(title)));
    out.push_str("  <prolog>\n");
    if !doc.title_page.author.trim().is_empty() {
        out.push_str(&format!(
            "    <author>{}</author>\n",
            xml_escape(&doc.title_page.author)
        ));
    }
    let metadata = [
        (TitleField::Credit, "credit"),
        (TitleField::Source, "source"),
        (TitleField::DraftDate, "draft-date"),
        (TitleField::Contact, "contact"),
    ];
    if metadata
        .iter()
        .any(|(field, _)| !doc.title_page.text(*field).trim().is_empty())
    {
        out.push_str("    <metadata>\n");
        for (field, name) in metadata {
            let value = doc.title_page.text(field);
            if !value.trim().is_empty() {
                out.push_str(&format!(
                    "      <othermeta name=\"{name}\" content=\"{}\"/>\n",
                    xml_escape(value)
                ));
            }
        }
        out.push_str("    </metadata>\n");
    }
    out.push_str("  </prolog>\n  <body>\n");
    for paragraph in &doc.paragraphs {
        let class = outputclass(doc, paragraph);
        if paragraph.kind == Element::PageBreak {
            out.push_str(&format!("    <p outputclass=\"{class}\"/>\n"));
        } else {
            out.push_str(&format!("    <p outputclass=\"{class}\">"));
            if paragraph.kind == Element::SceneHeading
                && let Some(number) = paragraph
                    .scene_number
                    .as_deref()
                    .filter(|number| !number.trim().is_empty())
            {
                out.push_str(&format!(
                    "<ph outputclass=\"scriptcraft-scene-number\">{}</ph> ",
                    xml_escape(number)
                ));
            }
            out.push_str(&styled_content(&paragraph.text, paragraph.style));
            out.push_str("</p>\n");
        }
    }
    out.push_str("  </body>\n</topic>\n");
    out
}
