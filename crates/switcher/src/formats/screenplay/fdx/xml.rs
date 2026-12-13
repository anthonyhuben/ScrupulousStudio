//! Bounded XML tree. Foreign FDX data is retained as data, never evaluated.
use super::{Result, invalid};
use quick_xml::{
    Reader,
    escape::{escape, partial_escape},
    events::{BytesStart, Event},
};

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Child {
    Element(Node),
    Text(String),
    Comment(String),
    Instruction(String),
}
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Node {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<Child>,
}
impl Node {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.into(),
            attrs: Vec::new(),
            children: Vec::new(),
        }
    }
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
    pub fn set(&mut self, name: &str, value: impl Into<String>) {
        let value = value.into();
        if let Some((_, v)) = self.attrs.iter_mut().find(|(k, _)| k == name) {
            *v = value;
        } else {
            self.attrs.push((name.into(), value));
        }
    }
    pub fn remove(&mut self, name: &str) {
        self.attrs.retain(|(k, _)| k != name);
    }
    pub fn elements(&self) -> impl Iterator<Item = &Node> {
        self.children.iter().filter_map(|c| {
            if let Child::Element(n) = c {
                Some(n)
            } else {
                None
            }
        })
    }
    pub fn elements_mut(&mut self) -> impl Iterator<Item = &mut Node> {
        self.children.iter_mut().filter_map(|c| {
            if let Child::Element(n) = c {
                Some(n)
            } else {
                None
            }
        })
    }
    pub fn child(&self, name: &str) -> Option<&Node> {
        self.elements().find(|n| n.name == name)
    }
    pub fn put(&mut self, node: Node) {
        if let Some(n) = self.elements_mut().find(|n| n.name == node.name) {
            *n = node;
        } else {
            self.children.push(Child::Element(node));
        }
    }
    pub fn text(&self) -> String {
        self.children
            .iter()
            .filter_map(|c| {
                if let Child::Text(s) = c {
                    Some(s.as_str())
                } else {
                    None
                }
            })
            .collect()
    }
    pub fn validate_xml_characters(&self) -> Result<()> {
        fn valid(value: &str) -> bool {
            value.chars().all(|c| {
                matches!(
                    c,
                    '\t' | '\n' | '\r' | '\u{20}'..='\u{d7ff}'
                        | '\u{e000}'..='\u{fffd}'
                        | '\u{10000}'..='\u{10ffff}'
                )
            })
        }
        if self.attrs.iter().any(|(_, value)| !valid(value)) {
            return Err(invalid(
                "attribute contains a character XML 1.0 cannot represent",
            ));
        }
        for child in &self.children {
            match child {
                Child::Element(node) => node.validate_xml_characters()?,
                Child::Text(value) | Child::Comment(value) | Child::Instruction(value)
                    if !valid(value) =>
                {
                    return Err(invalid(
                        "content contains a character XML 1.0 cannot represent",
                    ));
                }
                _ => {}
            }
        }
        Ok(())
    }
    pub fn serialize(&self, out: &mut String) {
        self.serialize_at(out, None);
    }
    pub fn serialize_indented(&self, out: &mut String) {
        self.serialize_at(out, Some(0));
    }
    fn serialize_at(&self, out: &mut String, depth: Option<usize>) {
        out.push('<');
        out.push_str(&self.name);
        for (k, v) in &self.attrs {
            out.push(' ');
            out.push_str(k);
            out.push_str("=\"");
            let escaped = escape(v);
            if v.contains(['\n', '\t']) {
                out.push_str(&escaped.replace('\n', "&#10;").replace('\t', "&#9;"));
            } else {
                out.push_str(&escaped);
            }
            out.push('"');
        }
        if self.children.is_empty() {
            out.push_str("/>");
            return;
        }
        out.push('>');
        let indent = depth.filter(|_| {
            self.attr("xml:space") != Some("preserve")
                && self.elements().next().is_some()
                && self.children.iter().all(|child| {
                    !matches!(child, Child::Text(s) if !s.trim().is_empty() || !s.contains('\n'))
                })
        });
        for c in &self.children {
            if let Some(depth) = indent {
                if matches!(c, Child::Text(_)) {
                    continue;
                }
                out.push('\n');
                out.extend(std::iter::repeat_n(' ', (depth + 1) * 2));
            }
            match c {
                Child::Element(n) => n.serialize_at(out, indent.map(|depth| depth + 1)),
                Child::Text(s) => out.push_str(&partial_escape(s)),
                Child::Comment(s) => {
                    out.push_str("<!--");
                    out.push_str(s);
                    out.push_str("-->");
                }
                Child::Instruction(s) => {
                    out.push_str("<?");
                    out.push_str(s);
                    out.push_str("?>");
                }
            }
        }
        if let Some(depth) = indent {
            out.push('\n');
            out.extend(std::iter::repeat_n(' ', depth * 2));
        }
        out.push_str("</");
        out.push_str(&self.name);
        out.push('>');
    }
}
fn start(e: &BytesStart<'_>) -> Result<Node> {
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
fn append(stack: &mut [Node], root: &mut Option<Node>, n: Node) -> Result<()> {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(Child::Element(n));
    } else if root.replace(n).is_some() {
        return Err(invalid("multiple root elements"));
    }
    Ok(())
}
pub(super) fn parse(text: &str) -> Result<Node> {
    parse_with_report(text).map(|(root, _)| root)
}

pub(super) fn parse_with_report(text: &str) -> Result<(Node, usize)> {
    if text.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
        return Err(invalid("file exceeds 16 MiB"));
    }
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let mut reader = Reader::from_str(text);
    reader.config_mut().check_comments = true;
    reader.config_mut().check_end_names = false;
    reader.config_mut().allow_dangling_amp = true;
    let mut stack: Vec<Node> = Vec::new();
    let mut root = None;
    let mut count = 0;
    let mut repairs = 0;
    loop {
        let event = reader.read_event().map_err(invalid)?;
        match event {
            Event::Start(e) => {
                count += 1;
                if stack.len() >= 64 || count > 500_000 {
                    return Err(invalid("XML structure limit exceeded"));
                }
                stack.push(start(&e)?);
            }
            Event::Empty(e) => {
                count += 1;
                if stack.len() >= 64 || count > 500_000 {
                    return Err(invalid("XML structure limit exceeded"));
                }
                append(&mut stack, &mut root, start(&e)?)?;
            }
            Event::End(e) => {
                let name = e.name();
                // Some third-party files use Dialogue as a main-script paragraph
                // tag or mix it with the corresponding Paragraph start/end tag.
                let dialogue_alias = stack.len() == 3
                    && stack[0].name == "FinalDraft"
                    && stack[1].name == "Content"
                    && match (stack[2].name.as_str(), name.as_ref()) {
                        ("Dialogue", "Dialogue" | "Paragraph") => stack[2].attrs.is_empty(),
                        ("Paragraph", "Dialogue") => stack[2].attr("Type") == Some("Dialogue"),
                        _ => false,
                    }
                    && stack[2].elements().all(|node| node.name == "Text");
                if dialogue_alias || stack.last().is_some_and(|node| node.name == name.as_ref()) {
                    let mut n = stack
                        .pop()
                        .ok_or_else(|| invalid("unexpected closing tag"))?;
                    if dialogue_alias {
                        n.name = "Paragraph".into();
                        n.set("Type", "Dialogue");
                        repairs += 1;
                    }
                    append(&mut stack, &mut root, n)?;
                } else {
                    let Some(index) = stack.iter().rposition(|node| node.name == name.as_ref())
                    else {
                        return Err(invalid("unexpected closing tag"));
                    };
                    let missing = &stack[index + 1..];
                    if missing.is_empty()
                        || missing
                            .iter()
                            .any(|node| !matches!(node.name.as_str(), "Text" | "Paragraph"))
                    {
                        return Err(invalid("mismatched closing tag"));
                    }
                    repairs += missing.len();
                    while stack.len() > index + 1 {
                        let n = stack.pop().ok_or_else(|| invalid("incomplete document"))?;
                        append(&mut stack, &mut root, n)?;
                    }
                    let n = stack
                        .pop()
                        .ok_or_else(|| invalid("unexpected closing tag"))?;
                    append(&mut stack, &mut root, n)?;
                }
            }
            Event::Text(t) => {
                let s = t
                    .xml_content(quick_xml::XmlVersion::Implicit1_0)
                    .into_owned();
                if s.contains('&') {
                    if stack.get(1).is_none_or(|node| node.name != "Content")
                        || stack.last().is_none_or(|node| {
                            !matches!(node.name.as_str(), "Paragraph" | "Dialogue" | "Text")
                        })
                    {
                        return Err(invalid("unescaped ampersand outside script text"));
                    }
                    repairs += s.bytes().filter(|&byte| byte == b'&').count();
                }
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
            Event::Comment(e) => {
                if let Some(n) = stack.last_mut() {
                    n.children.push(Child::Comment(e.as_ref().to_owned()));
                }
            }
            Event::PI(e) => {
                if let Some(n) = stack.last_mut() {
                    n.children.push(Child::Instruction(e.as_ref().into()));
                }
            }
            Event::DocType(_) => return Err(invalid("DTD and external entities are not allowed")),
            Event::Eof => break,
            Event::Decl(_) => {}
        }
    }
    if !stack.is_empty() {
        let recoverable_eof = root.is_none()
            && stack.first().is_some_and(|node| node.name == "FinalDraft")
            && stack.get(1).is_some_and(|node| node.name == "Content")
            && stack.iter().skip(2).any(|node| node.name == "Paragraph")
            && stack
                .iter()
                .skip(2)
                .all(|node| matches!(node.name.as_str(), "Text" | "Paragraph"));
        if !recoverable_eof {
            return Err(invalid("incomplete document"));
        }
        repairs += stack.len();
        while let Some(n) = stack.pop() {
            append(&mut stack, &mut root, n)?;
        }
    }
    let root = root.ok_or_else(|| invalid("missing root"))?;
    if root.name != "FinalDraft"
        || root.attr("DocumentType").is_some_and(|s| s != "Script")
        || root.child("Content").is_none()
    {
        return Err(invalid("expected a FinalDraft Script with Content"));
    }
    Ok((root, repairs))
}
