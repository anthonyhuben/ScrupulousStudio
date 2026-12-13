//! Native FDX with retained foreign metadata and stable paragraph bindings.
pub mod diagnostics;
mod editor_state;
mod interchange;
mod native;
mod notes;
mod positions;
mod presentation;
mod production;
mod running_text;
mod spelling;
mod tags;
mod version12;
mod version13;
mod xml;
use crate::{Error, Result};
use scrupulous_studio_doc::{
    Document, Element, FdxSource, Id, Paper, Paragraph, ParagraphFormatOverride, SmartCategory,
    SmartTypes, TextStyle, TextStyleRange, TitleAlignment, TitleField, TitleFormat, TitlePage,
};
use std::collections::{BTreeMap, BTreeSet};
use xml::{Child, Node};

fn invalid(e: impl std::fmt::Display) -> Error {
    Error::Invalid(format!("Invalid FDX: {e}"))
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct FdxIssue {
    pub code: &'static str,
    pub class: &'static str,
    pub message: String,
    pub count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paragraph: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct FdxReadResult {
    pub document: Document,
    pub issues: Vec<FdxIssue>,
}

#[derive(Clone, Debug)]
pub struct FdxWriteResult {
    pub xml: String,
    pub issues: Vec<FdxIssue>,
}

/// Final Draft application version targeted by a version-specific FDX export.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum FdxTargetVersion {
    FinalDraft11,
    #[serde(alias = "FinalDraft12And13")]
    FinalDraft12,
    FinalDraft13,
}

impl FdxTargetVersion {
    fn xml_version(self) -> &'static str {
        match self {
            Self::FinalDraft11 | Self::FinalDraft12 => "5",
            Self::FinalDraft13 => version13::REVISION,
        }
    }
}

fn issue(
    code: &'static str,
    class: &'static str,
    message: impl Into<String>,
    count: usize,
    paragraph: Option<usize>,
) -> FdxIssue {
    FdxIssue {
        code,
        class,
        message: message.into(),
        count,
        paragraph,
    }
}
fn repaired_xml_issue(count: usize) -> FdxIssue {
    issue(
        "malformed_xml_repaired",
        "warning",
        format!(
            "The FDX markup needed {count} repairs for issues such as unclosed elements, mismatched tags, or unescaped ampersands. Review the imported script."
        ),
        count,
        None,
    )
}
fn kind(n: &Node) -> Element {
    if let Some(k) = n.attr("ScriptCraftElement") {
        return match k {
            "Section" => Element::Section,
            "Synopsis" => Element::Synopsis,
            "PageBreak" => Element::PageBreak,
            _ => kind_name(n.attr("Type").unwrap_or("Action")),
        };
    }
    if n.attr("Type") == Some("General")
        && n.attr("StartsNewPage") == Some("Yes")
        && n.attrs.iter().all(|(name, _)| {
            matches!(
                name.as_str(),
                "Type" | "StartsNewPage" | "ScriptCraftId" | "id" | "OutlineLevel"
            )
        })
        && n.elements().all(|child| child.name == "Text")
        && text(n).trim().is_empty()
    {
        return Element::PageBreak;
    }
    if matches!(n.attr("Type"), Some("General" | "Action")) && n.attr("Alignment") == Some("Center")
    {
        Element::Centered
    } else {
        kind_name(n.attr("Type").unwrap_or("Action"))
    }
}
fn kind_name(s: &str) -> Element {
    let s = s.trim();
    match s {
        "Scene Heading" | "SceneHeading" => Element::SceneHeading,
        "Character" => Element::Character,
        "Dialogue" => Element::Dialogue,
        "Parenthetical" => Element::Parenthetical,
        "Transition" => Element::Transition,
        "Shot" => Element::Shot,
        "General" | "Cast List" | "New Act" | "End of Act" | "Chapter Subtitle" => Element::General,
        "Lyric" | "Lyrics" => Element::Lyrics,
        "Summary" | "Synopsis" | "Outline Body" => Element::Synopsis,
        "Outline 1" | "Outline 2" | "Outline 3" | "Outline 4" => Element::Section,
        "Section" => Element::Section,
        "Centered" => Element::Centered,
        "Page Break" => Element::PageBreak,
        _ => Element::Action,
    }
}
fn text(n: &Node) -> String {
    let runs: Vec<_> = n.elements().filter(|n| n.name == "Text").collect();
    if runs.is_empty() {
        direct_text(n).unwrap_or_default()
    } else {
        runs.into_iter().map(Node::text).collect()
    }
}
fn direct_text(n: &Node) -> Option<String> {
    if n.elements().any(|child| child.name == "Text") {
        return None;
    }
    let value = n.text();
    if value.is_empty() || (n.elements().next().is_some() && value.trim().is_empty()) {
        None
    } else {
        Some(value)
    }
}
fn summary_text(n: &Node) -> String {
    let Some(summary) = n.child("Summary") else {
        return String::new();
    };
    let paragraphs: Vec<_> = summary
        .elements()
        .filter(|child| child.name == "Paragraph")
        .map(text)
        .collect();
    if paragraphs.is_empty() {
        let plain = summary.text();
        if plain.is_empty() {
            text(summary)
        } else {
            plain
        }
    } else {
        paragraphs.join("\n")
    }
}
fn style(s: &str) -> TextStyle {
    let parts: BTreeSet<_> = s
        .split(['+', ' ', ','])
        .filter(|part| !part.is_empty() && *part != "0")
        .map(str::to_ascii_lowercase)
        .collect();
    TextStyle {
        bold: parts.contains("bold"),
        italic: parts.contains("italic"),
        underline: parts.contains("underline"),
        strikethrough: parts.contains("strikeout")
            || parts.contains("strike")
            || parts.contains("strikethrough"),
        highlight: false,
    }
}
const EDITABLE_STYLE_TOKENS: &[&str] = &[
    "Bold",
    "Italic",
    "Underline",
    "Strikeout",
    "Strike",
    "Strikethrough",
    "Normal",
    "0",
];
fn has_style_token(styles: &str, wanted: &str) -> bool {
    styles
        .split(['+', ' ', ','])
        .any(|part| part.trim().eq_ignore_ascii_case(wanted))
}
fn paragraph_style(n: &Node, inherited: TextStyle) -> TextStyle {
    let mut runs = n.elements().filter(|child| child.name == "Text").peekable();
    if runs.peek().is_none() {
        return inherited;
    }
    let mut combined = TextStyle::default();
    for run in runs {
        let value = run.attr("Style").map_or(inherited, style);
        combined.bold |= value.bold;
        combined.italic |= value.italic;
        combined.underline |= value.underline;
        combined.strikethrough |= value.strikethrough;
    }
    combined
}
fn read_style_ranges(node: &Node, inherited: TextStyle, base: TextStyle) -> Vec<TextStyleRange> {
    let mut ranges = Vec::new();
    let mut offset = 0;
    for run in node.elements().filter(|child| child.name == "Text") {
        let end = offset + run.text().chars().count();
        let style = run.attr("Style").map_or(inherited, style);
        if style != base {
            TextStyleRange::push(&mut ranges, offset, end, style);
        }
        offset = end;
    }
    ranges
}
fn paragraph(n: &Node, id: Id, dual: bool) -> Paragraph {
    let mut p = Paragraph::new(id, kind(n), text(n));
    p.style = paragraph_style(n, TextStyle::default());
    p.scene_number = n
        .attr("Number")
        .filter(|number| !number.is_empty())
        .map(str::to_owned);
    if let Some(sp) = n.child("SceneProperties") {
        let summary = summary_text(sp);
        let summary = summary.trim();
        p.synopsis = if sp.child("Summary").is_none() {
            sp.attr("Title").unwrap_or("").trim().to_owned()
        } else {
            summary.to_owned()
        };
        if let Some(color) = sp.attr("Color").and_then(production::parse_color) {
            p.color = color;
        }
        if p.scene_number.is_none() {
            p.scene_number = sp
                .attr("Number")
                .filter(|number| !number.is_empty())
                .map(str::to_owned);
        }
    }
    p.dual = dual;
    p.omitted = n.attr("ScriptCraftOmitted") == Some("Yes");
    if p.kind == Element::SceneHeading
        && text(n).trim().eq_ignore_ascii_case("OMITTED")
        && n.child("SceneProperties").is_some_and(|properties| {
            properties.attr("Locked") == Some("Yes")
                && properties.attr("Length").is_none_or(|length| length == "0")
        })
    {
        p.omitted = true;
    }
    p.definition = n
        .attr("ScriptCraftDefinition")
        .map(str::to_owned)
        .or_else(|| {
            n.attr("Type")
                .filter(|name| {
                    matches!(
                        *name,
                        "Cast List"
                            | "New Act"
                            | "End of Act"
                            | "Outline Body"
                            | "Outline 1"
                            | "Outline 2"
                            | "Outline 3"
                            | "Outline 4"
                    )
                })
                .map(str::to_owned)
        });
    p
}
fn fixed_attr(n: &Node, name: &str, scale: f64, max: i32) -> Option<i32> {
    let raw = n.attr(name)?.trim().parse::<f64>().ok()?;
    let scaled = raw * scale;
    if !scaled.is_finite() || scaled.abs() > f64::from(max) {
        return None;
    }
    Some(scaled.round() as i32)
}
fn parse_alignment(value: &str) -> Option<TitleAlignment> {
    match value {
        "Left" => Some(TitleAlignment::Left),
        "Center" => Some(TitleAlignment::Center),
        "Right" => Some(TitleAlignment::Right),
        "Full" | "Justify" => Some(TitleAlignment::Justify),
        _ => None,
    }
}
fn paragraph_format_override(
    n: &Node,
    baseline: Option<&scrupulous_studio_doc::ElementDefinition>,
    hidden_text: bool,
) -> Option<ParagraphFormatOverride> {
    let element = kind(n);
    let alignment = n
        .attr("Alignment")
        .and_then(parse_alignment)
        .filter(|value| !(element == Element::Centered && *value == TitleAlignment::Center));
    let first_indent_milli_inches = fixed_attr(n, "FirstIndent", 1000.0, 85_000).filter(|value| {
        baseline.is_none_or(|base| *value != (base.first_line_indent * 1000.0).round() as i32)
    });
    let left_indent_milli_inches = fixed_attr(n, "LeftIndent", 1000.0, 85_000)
        .filter(|value| baseline.is_none_or(|base| *value != (base.left * 1000.0).round() as i32));
    let right_indent_milli_inches = fixed_attr(n, "RightIndent", 1000.0, 85_000)
        .filter(|value| baseline.is_none_or(|base| *value != (base.right * 1000.0).round() as i32));
    let space_before_centi_points = fixed_attr(n, "SpaceBefore", 100.0, 21_600).filter(|value| {
        baseline.is_none_or(|base| {
            *value != (base.space_before * base.font_size * 100.0).round() as i32
        })
    });
    let spacing_hundredths = fixed_attr(n, "Spacing", 100.0, 300)
        .filter(|value| (50..=300).contains(value))
        .filter(|value| baseline.is_none_or(|base| *value != (base.spacing * 100.0).round() as i32))
        .map(|value| value as u16);
    let starts_new_page = match n.attr("StartsNewPage") {
        Some("Yes") => Some(true),
        Some("No") => Some(false),
        _ => None,
    }
    .filter(|value| {
        element != Element::PageBreak && baseline.is_none_or(|base| *value != base.start_new_page)
    });
    let alignment = alignment.filter(|value| baseline.is_none_or(|base| *value != base.alignment));
    let format = ParagraphFormatOverride {
        hidden_text,
        alignment,
        first_indent_milli_inches,
        left_indent_milli_inches,
        right_indent_milli_inches,
        space_before_centi_points,
        spacing_hundredths,
        starts_new_page,
        ..Default::default()
    };
    let populated = format.hidden_text
        || format.alignment.is_some()
        || format.first_indent_milli_inches.is_some()
        || format.left_indent_milli_inches.is_some()
        || format.right_indent_milli_inches.is_some()
        || format.space_before_centi_points.is_some()
        || format.spacing_hundredths.is_some()
        || format.starts_new_page.is_some();
    populated.then_some(format)
}
fn element_settings(root: &Node) -> Vec<scrupulous_studio_doc::ElementDefinition> {
    let mut defs = scrupulous_studio_doc::standard_elements();
    let revision6 = root.attr("Version") == Some(version13::REVISION);
    for node in root.elements().filter(|n| n.name == "ElementSettings") {
        let Some(name) = node.attr("Type") else {
            continue;
        };
        let mut def = defs
            .iter()
            .find(|d| d.name == name)
            .cloned()
            .unwrap_or_else(|| scrupulous_studio_doc::ElementDefinition {
                name: name.into(),
                paginate_as: match (revision6, name) {
                    (true, "Summary" | "Note") => Element::Synopsis,
                    (true, "Sequence") => Element::SceneHeading,
                    _ => Element::General,
                },
                ..Default::default()
            });
        if let Some(font) = node.child("FontSpec") {
            if let Some(size) = font
                .attr("Size")
                .and_then(|s| s.parse::<f32>().ok())
                .filter(|size| (6.0..=36.0).contains(size))
            {
                def.font_size = size;
            }
            if let Some(styles) = font.attr("Style") {
                def.style = style(styles);
                def.uppercase = has_style_token(styles, "AllCaps");
            }
        }
        if let Some(p) = node.child("ParagraphSpec") {
            if let Some(alignment) = p.attr("Alignment").and_then(parse_alignment) {
                def.alignment = alignment;
            }
            if let Some(spacing) = p
                .attr("Spacing")
                .and_then(|s| s.parse::<f32>().ok())
                .filter(|spacing| (0.5..=3.0).contains(spacing))
            {
                def.spacing = spacing;
            }
            if let Some(before) = p
                .attr("SpaceBefore")
                .and_then(|s| s.parse::<f32>().ok())
                .filter(|before| (0.0..=def.font_size * 6.0).contains(before))
            {
                def.space_before = before / def.font_size;
            }
            let left = p
                .attr("LeftIndent")
                .and_then(|s| s.parse().ok())
                .unwrap_or(def.left);
            let right = p
                .attr("RightIndent")
                .and_then(|s| s.parse().ok())
                .unwrap_or(def.right);
            if left >= 0.0 && right <= 8.5 && right - left >= 0.25 {
                def.left = left;
                def.right = right;
            }
            if let Some(first) = fixed_attr(p, "FirstIndent", 1000.0, 85_000) {
                def.first_line_indent = first as f32 / 1000.0;
            }
            if let Some(start) = p.attr("StartsNewPage") {
                def.start_new_page = start == "Yes";
            }
        }
        if let Some(b) = node.child("Behavior") {
            if let Some(kind) = b.attr("PaginateAs").filter(|kind| !kind.is_empty()) {
                def.paginate_as = if revision6 && kind == "Outline" {
                    if name == "Note" {
                        Element::Synopsis
                    } else {
                        Element::Section
                    }
                } else {
                    kind_name(kind)
                };
            }
            if let Some(next) = b.attr("ReturnKey") {
                def.next_element = next.into();
            }
            if let Some(shortcut) = b.attr("Shortcut") {
                def.shortcut = shortcut.parse().ok();
            } else if let Some(shortcut) = b.attr("WinShortcut") {
                def.shortcut = shortcut.parse().ok();
            }
        }
        if let Some(outline) = node.child("Outline") {
            def.outline = version13::read_element_outline(outline);
        }
        if let Some(index) = defs.iter().position(|d| d.name == name) {
            defs[index] = def;
        } else {
            defs.push(def);
        }
    }
    let mut shortcuts = BTreeSet::new();
    for def in &mut defs {
        if def.shortcut.is_some_and(|n| n > 9 || !shortcuts.insert(n)) {
            def.shortcut = None;
        }
    }
    let names: BTreeSet<String> = defs.iter().map(|d| d.name.clone()).collect();
    for def in &mut defs {
        if !names.contains(&def.next_element) {
            def.next_element = "Action".into();
        }
    }
    defs
}
fn infer_custom_elements(
    definitions: &mut Vec<scrupulous_studio_doc::ElementDefinition>,
    nodes: &[(&Node, bool)],
) -> BTreeSet<String> {
    let known_types = [
        "Scene Heading",
        "SceneHeading",
        "Action",
        "Character",
        "Dialogue",
        "Parenthetical",
        "Transition",
        "Shot",
        "General",
        "Cast List",
        "New Act",
        "End of Act",
        "Chapter Subtitle",
        "Centered",
        "Page Break",
        "Section",
        "Lyrics",
        "Lyric",
        "Summary",
        "Synopsis",
        "Outline Body",
        "Outline 1",
        "Outline 2",
        "Outline 3",
        "Outline 4",
    ];
    let mut inferred = BTreeSet::new();
    for (node, _) in nodes {
        let Some(name) = node
            .attr("ScriptCraftDefinition")
            .or_else(|| node.attr("Type"))
            .filter(|name| !name.trim().is_empty())
        else {
            continue;
        };
        if known_types.contains(&name)
            || definitions.iter().any(|definition| definition.name == name)
        {
            continue;
        }
        let mut definition = definitions
            .iter()
            .find(|definition| definition.name == "Action")
            .cloned()
            .unwrap_or_default();
        definition.name = name.to_owned();
        definition.shortcut = None;
        definitions.push(definition);
        inferred.insert(name.to_owned());
    }
    inferred
}
// Only paragraphs belonging to the script are visited. SceneProperties and title-page
// paragraphs have separate meanings and must never become screenplay elements.
fn script_nodes<'a>(n: &'a Node, out: &mut Vec<(&'a Node, bool)>, dual: bool) {
    let mut characters = 0;
    for child in n.elements() {
        if child.name == "DualDialogue" {
            script_nodes(child, out, true);
        } else if child.name == "Paragraph" {
            if child.child("DualDialogue").is_some() {
                for group in child
                    .elements()
                    .filter(|child| child.name == "DualDialogue")
                {
                    script_nodes(group, out, true);
                }
            } else {
                let second = dual && kind(child) == Element::Character && characters == 1;
                if kind(child) == Element::Character {
                    characters += 1;
                }
                out.push((child, second));
            }
        }
    }
}
fn hidden_element_types(root: &Node) -> BTreeSet<String> {
    root.elements()
        .filter(|node| node.name == "ElementSettings")
        .filter(|node| {
            node.child("FontSpec")
                .and_then(|font| font.attr("Style"))
                .is_some_and(|styles| has_style_token(styles, "HiddenText"))
        })
        .filter_map(|node| node.attr("Type").map(str::to_owned))
        .collect()
}
fn mark_hidden_paragraphs(node: &mut Node, hidden_types: &BTreeSet<String>) {
    if node.name == "Paragraph"
        && node.attr("ScriptCraftElement").is_none()
        && node
            .attr("Type")
            .is_some_and(|name| hidden_types.contains(name) && kind_name(name) != Element::Section)
    {
        // Hidden element styles have no direct editor equivalent. Synopsis is the
        // closest non-printing element and keeps the text out of the screenplay.
        node.set("ScriptCraftElement", "Synopsis");
    }
    if matches!(node.name.as_str(), "Content" | "DualDialogue" | "Paragraph") {
        for child in node.elements_mut() {
            if matches!(
                child.name.as_str(),
                "Content" | "DualDialogue" | "Paragraph"
            ) {
                mark_hidden_paragraphs(child, hidden_types);
            }
        }
    }
}
fn title(root: &Node) -> (TitlePage, bool) {
    let Some(content) = root.child("TitlePage").and_then(|n| n.child("Content")) else {
        return (Document::default().title_page, false);
    };
    let mut title = TitlePage::default();
    let rows = title_rows(content);
    let has_text = !rows.is_empty();
    for (index, field) in rows {
        let Child::Element(p) = &content.children[index] else {
            continue;
        };
        let value = text(p);
        if title.text(field).is_empty() {
            let mut format = TitleFormat {
                alignment: p
                    .attr("Alignment")
                    .and_then(parse_alignment)
                    .unwrap_or_default(),
                uppercase: p.attr("ScriptCraftUppercase") == Some("Yes"),
                ..Default::default()
            };
            for run in p.elements().filter(|n| n.name == "Text") {
                let styles = run.attr("Style").unwrap_or("");
                let s = style(styles);
                format.style.bold |= s.bold;
                format.style.italic |= s.italic;
                format.style.underline |= s.underline;
                format.strikethrough |= s.strikethrough;
                format.uppercase |= has_style_token(styles, "AllCaps");
            }
            title.set_format(field, format);
        }
        let dest = title.text_mut(field);
        if !dest.is_empty() {
            dest.push('\n');
        }
        dest.push_str(&value);
    }
    (title, has_text)
}

fn title_rows(content: &Node) -> Vec<(usize, TitleField)> {
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    for (index, child) in content.children.iter().enumerate() {
        let Child::Element(row) = child else {
            continue;
        };
        if row.name != "Paragraph" {
            continue;
        }
        let value = text(row);
        if value.trim().is_empty() {
            continue;
        }
        let field = title_field(row, &value, &seen);
        seen.insert(field);
        rows.push((index, field));
    }
    rows
}

fn title_field_binding(p: &Node) -> Option<TitleField> {
    let field = p.attr("ScriptCraftField")?;
    TitleField::ALL
        .into_iter()
        .find(|candidate| candidate.name() == field)
}

fn title_field(p: &Node, value: &str, seen: &BTreeSet<TitleField>) -> TitleField {
    use TitleField::*;
    if let Some(field) = title_field_binding(p) {
        return field;
    }
    if !seen.contains(&Title) {
        return Title;
    }

    let lower = value.trim().to_lowercase();
    let starts_with = |label: &str| {
        lower.strip_prefix(label).is_some_and(|rest| {
            rest.is_empty() || rest.starts_with(|c: char| c.is_whitespace() || c == ':')
        })
    };
    if [
        "written by",
        "by",
        "screenplay by",
        "teleplay by",
        "story by",
    ]
    .into_iter()
    .any(starts_with)
    {
        return Credit;
    }
    if starts_with("based on") || starts_with("adapted from") {
        return Source;
    }
    let digits = lower.bytes().filter(u8::is_ascii_digit).count();
    let date_words = [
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
    ];
    if starts_with("draft")
        || starts_with("revised")
        || lower.ends_with(" draft")
        || (digits >= 3
            && lower
                .split(|c: char| !c.is_alphabetic())
                .any(|word| date_words.contains(&word)))
        || (lower.len() == 10
            && digits == 8
            && lower.as_bytes().get(4) == Some(&b'-')
            && lower.as_bytes().get(7) == Some(&b'-'))
    {
        return DraftDate;
    }
    if lower.contains('@')
        || starts_with("phone")
        || starts_with("tel")
        || starts_with("contact")
        || starts_with("email")
        || digits >= 7
        || (seen.contains(&Author)
            && matches!(
                p.attr("Alignment"),
                Some("Left" | "Right" | "Full" | "Justify")
            ))
    {
        return Contact;
    }
    if !seen.contains(&Author) {
        Author
    } else if seen.contains(&Credit) || seen.contains(&Source) {
        Source
    } else {
        Author
    }
}
fn paper(root: &Node) -> Paper {
    let size = root.child("PageLayout").and_then(|n| n.child("PageSize"));
    let Some(width) = size
        .and_then(|n| n.attr("Width"))
        .and_then(|s| s.parse::<f32>().ok())
    else {
        return Paper::Letter;
    };
    let Some(height) = size
        .and_then(|n| n.attr("Height"))
        .and_then(|s| s.parse::<f32>().ok())
    else {
        return Paper::Letter;
    };
    Paper::from_points(width * 72.0, height * 72.0).unwrap_or(Paper::Letter)
}
fn numbers(root: &Node) -> bool {
    root.child("SceneNumberOptions").is_some_and(|n| {
        n.attr("ShowNumbersOnLeft") == Some("Yes") || n.attr("ShowNumbersOnRight") == Some("Yes")
    })
}

fn import_issues(
    root: &Node,
    nodes: &[(&Node, bool)],
    definitions: &[scrupulous_studio_doc::ElementDefinition],
    inferred_custom_types: &BTreeSet<String>,
) -> Vec<FdxIssue> {
    let known_types = [
        "Scene Heading",
        "SceneHeading",
        "Action",
        "Character",
        "Dialogue",
        "Parenthetical",
        "Transition",
        "Shot",
        "General",
        "Cast List",
        "New Act",
        "End of Act",
        "Chapter Subtitle",
        "Centered",
        "Page Break",
        "Section",
        "Lyrics",
        "Lyric",
        "Summary",
        "Synopsis",
        "Outline Body",
        "Outline 1",
        "Outline 2",
        "Outline 3",
        "Outline 4",
    ];
    let mut unknown_count = 0;
    let mut unknown_first = None;
    let mut unknown_example = None;
    let mut inferred_custom_count = 0;
    let mut inferred_custom_first = None;
    let mut inferred_custom_example = None;
    let mut unsupported_style_count = 0;
    let mut unsupported_style_first = None;
    let mut unsupported_style_example = None;
    let revision_ids: BTreeSet<&str> = root
        .child("Revisions")
        .into_iter()
        .flat_map(Node::elements)
        .filter(|node| node.name == "Revision")
        .filter_map(|node| node.attr("ID"))
        .collect();
    let mut missing_revision_count = 0;
    let mut missing_revision_first = None;
    let mut missing_revision_example = None;
    let mut direct_text_count = 0;
    let mut direct_text_first = None;

    for (index, (node, _)) in nodes.iter().enumerate() {
        if direct_text(node).is_some() {
            direct_text_count += 1;
            direct_text_first.get_or_insert(index + 1);
        }
        let type_name = node
            .attr("ScriptCraftDefinition")
            .or_else(|| node.attr("Type"))
            .unwrap_or("(no Type)");
        if inferred_custom_types.contains(type_name) {
            inferred_custom_count += 1;
            inferred_custom_first.get_or_insert(index + 1);
            inferred_custom_example.get_or_insert_with(|| type_name.to_owned());
        }
        if !known_types.contains(&type_name)
            && !definitions
                .iter()
                .any(|definition| definition.name == type_name)
        {
            unknown_count += 1;
            unknown_first.get_or_insert(index + 1);
            if unknown_example.is_none() {
                unknown_example = Some(type_name.to_owned());
            }
        }

        for run in node.elements().filter(|n| n.name == "Text") {
            let raw = run.attr("Style").unwrap_or("");
            for token in raw.split(['+', ' ', ',']).filter(|part| !part.is_empty()) {
                if !EDITABLE_STYLE_TOKENS
                    .iter()
                    .any(|known| token.eq_ignore_ascii_case(known))
                {
                    unsupported_style_count += 1;
                    unsupported_style_first.get_or_insert(index + 1);
                    if unsupported_style_example.is_none() {
                        unsupported_style_example = Some(token.to_owned());
                    }
                }
            }
            if let Some(revision) = run.attr("RevisionID")
                && !revision.is_empty()
                && revision != "0"
                && !revision_ids.contains(revision)
            {
                missing_revision_count += 1;
                missing_revision_first.get_or_insert(index + 1);
                missing_revision_example.get_or_insert_with(|| revision.to_owned());
            }
        }
        if let Some(revision) = node.attr("RevisionID")
            && !revision.is_empty()
            && revision != "0"
            && !revision_ids.contains(revision)
        {
            missing_revision_count += 1;
            missing_revision_first.get_or_insert(index + 1);
            missing_revision_example.get_or_insert_with(|| revision.to_owned());
        }
    }

    let mut issues = Vec::new();
    if inferred_custom_count > 0 {
        let example = inferred_custom_example.unwrap_or_else(|| "custom type".into());
        issues.push(issue(
            "inferred_custom_element",
            "warning",
            format!(
                "{inferred_custom_count} custom FDX paragraph(s), including '{example}', have no ElementSettings layout. They remain editable as custom elements and use Action formatting."
            ),
            inferred_custom_count,
            inferred_custom_first,
        ));
    }
    if unknown_count > 0 {
        let example = unknown_example.unwrap_or_else(|| "unknown type".into());
        issues.push(issue(
            "unknown_paragraph_type",
            "flattened",
            format!(
                "{unknown_count} FDX paragraph(s), including '{example}', use an unrecognized type and are treated as Action while editing. Their original XML is retained for FDX saves."
            ),
            unknown_count,
            unknown_first,
        ));
    }
    if direct_text_count > 0 {
        issues.push(issue(
            "direct_paragraph_text",
            "preserved",
            format!(
                "{direct_text_count} FDX paragraph(s) store their text directly. Scrupulous imports the text and writes it in standard FDX Text elements on export."
            ),
            direct_text_count,
            direct_text_first,
        ));
    }
    if unsupported_style_count > 0 {
        let example = unsupported_style_example.unwrap_or_else(|| "unknown style".into());
        issues.push(issue(
            "unsupported_run_style",
            "flattened",
            format!(
                "{unsupported_style_count} unsupported FDX text-style token(s), including '{example}', are not editable as Scrupulous formatting. Original run attributes are retained for FDX saves until formatting is changed."
            ),
            unsupported_style_count,
            unsupported_style_first,
        ));
    }
    if missing_revision_count > 0 {
        let example = missing_revision_example.unwrap_or_else(|| "unknown ID".into());
        issues.push(issue(
            "missing_revision_set",
            "flattened",
            format!(
                "{missing_revision_count} text run(s) or paragraph(s) refer to a missing FDX revision set, including ID '{example}'. The mark cannot be edited as a revision range."
            ),
            missing_revision_count,
            missing_revision_first,
        ));
    }
    let unsupported_page_markers = root
        .child("LockedPages")
        .into_iter()
        .flat_map(Node::elements)
        .filter(|node| node.name == "Page")
        .count();
    if unsupported_page_markers > 0 {
        issues.push(issue(
            "unmodeled_locked_page_markers",
            "preserved",
            format!("{unsupported_page_markers} FDX inserted-page marker(s) have labels but no text position. Their original XML is retained for FDX saves."),
            unsupported_page_markers,
            None,
        ));
    }
    let mut invalid_inline_count = 0;
    let mut invalid_inline_first = None;
    let mut unsupported_leading_count = 0;
    let mut unsupported_leading_first = None;
    for (index, (node, _)) in nodes.iter().enumerate() {
        let invalid = [
            ("FirstIndent", 1000.0, 85_000),
            ("LeftIndent", 1000.0, 85_000),
            ("RightIndent", 1000.0, 85_000),
            ("SpaceBefore", 100.0, 21_600),
        ]
        .iter()
        .any(|(name, scale, max)| {
            node.attr(name).is_some() && fixed_attr(node, name, *scale, *max).is_none()
        }) || node.attr("Spacing").is_some_and(|_| {
            fixed_attr(node, "Spacing", 100.0, 300)
                .is_none_or(|spacing| !(50..=300).contains(&spacing))
        }) || node.attr("Alignment").is_some_and(|alignment| {
            !matches!(alignment, "Left" | "Center" | "Right" | "Full" | "Justify")
        }) || node
            .attr("StartsNewPage")
            .is_some_and(|value| !matches!(value, "Yes" | "No"));
        if invalid {
            invalid_inline_count += 1;
            invalid_inline_first.get_or_insert(index + 1);
        }
        if node
            .attr("Leading")
            .is_some_and(|leading| !leading.eq_ignore_ascii_case("Regular"))
        {
            unsupported_leading_count += 1;
            unsupported_leading_first.get_or_insert(index + 1);
        }
    }
    if invalid_inline_count > 0 {
        issues.push(issue(
            "invalid_inline_paragraph_format",
            "flattened",
            format!(
                "{invalid_inline_count} paragraph(s) contain an invalid or out-of-range inline layout value. The value is retained in the source XML but ignored by Scrupulous."
            ),
            invalid_inline_count,
            invalid_inline_first,
        ));
    }
    if unsupported_leading_count > 0 {
        issues.push(issue(
            "unsupported_inline_leading",
            "flattened",
            format!(
                "{unsupported_leading_count} paragraph(s) use non-regular line leading. Scrupulous has no paragraph-level leading control; the source XML is retained for FDX saves."
            ),
            unsupported_leading_count,
            unsupported_leading_first,
        ));
    }
    if root
        .child("AltCollection")
        .is_some_and(|collection| collection.elements().next().is_some())
    {
        issues.push(issue(
            "unmodeled_alternate_dialogue",
            "preserved",
            "This FDX contains alternate dialogue. Scrupulous displays the active speech; the source alternatives remain in retained FDX data and are written back on FDX export.",
            1,
            None,
        ));
    }
    issues
}

fn declared_legacy_encoding(bytes: &[u8]) -> Option<String> {
    if bytes.starts_with(&[0xef, 0xbb, 0xbf])
        || bytes.starts_with(&[0xff, 0xfe])
        || bytes.starts_with(&[0xfe, 0xff])
    {
        return None;
    }
    let head = &bytes[..bytes.len().min(256)];
    let declaration = String::from_utf8_lossy(head).to_ascii_lowercase();
    if !declaration.trim_start().starts_with("<?xml") {
        return None;
    }
    let declaration = declaration
        .split_once("?>")
        .map_or(declaration.as_str(), |(declaration, _)| declaration);
    let (_, rest) = declaration.split_once("encoding")?;
    let rest = rest.trim_start().strip_prefix('=')?.trim_start();
    let quote = rest.chars().next()?;
    if quote != '\'' && quote != '"' {
        return None;
    }
    let value = rest[1..].split(quote).next()?.trim();
    matches!(value, "windows-1252" | "cp1252" | "iso-8859-1" | "latin1").then(|| value.to_owned())
}

fn decode_fdx_bytes(bytes: &[u8]) -> String {
    if let Some(encoding) = declared_legacy_encoding(bytes) {
        return if matches!(encoding.as_str(), "windows-1252" | "cp1252") {
            bytes
                .iter()
                .map(|&byte| crate::html::windows_1252(byte))
                .collect()
        } else {
            bytes.iter().map(|&byte| char::from(byte)).collect()
        };
    }
    crate::decode_text(bytes)
}

fn utf16_without_bom(bytes: &[u8]) -> Option<bool> {
    if bytes.len() < 4 || !bytes.len().is_multiple_of(2) {
        return None;
    }
    let big_endian = if bytes[1] == 0 && bytes[3] == 0 {
        false
    } else if bytes[0] == 0 && bytes[2] == 0 {
        true
    } else {
        return None;
    };
    let text = if big_endian {
        super::decode_utf16_be(bytes)
    } else {
        super::decode_utf16_le(bytes)
    };
    text.chars()
        .take(200)
        .all(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
        .then_some(big_endian)
}

fn utf16_has_invalid_units(bytes: &[u8], big_endian: bool) -> bool {
    bytes.len() % 2 != 0
        || char::decode_utf16(bytes.chunks_exact(2).map(|pair| {
            if big_endian {
                u16::from_be_bytes([pair[0], pair[1]])
            } else {
                u16::from_le_bytes([pair[0], pair[1]])
            }
        }))
        .any(|unit| unit.is_err())
}

fn encoding_issues(bytes: &[u8]) -> Vec<FdxIssue> {
    let mut issues = Vec::new();
    let (utf16, body, big_endian) = if let Some(body) = bytes.strip_prefix(&[0xff, 0xfe]) {
        (true, body, false)
    } else if let Some(body) = bytes.strip_prefix(&[0xfe, 0xff]) {
        (true, body, true)
    } else {
        (false, bytes, false)
    };
    if !utf16 && let Some(big_endian) = utf16_without_bom(bytes) {
        issues.push(issue(
            "encoding_utf16",
            "info",
            format!(
                "The FDX file uses UTF-16 {}-endian encoding without a byte-order mark.",
                if big_endian { "big" } else { "little" }
            ),
            1,
            None,
        ));
        if utf16_has_invalid_units(bytes, big_endian) {
            issues.push(issue(
                "encoding_lossy",
                "warning",
                "Invalid UTF-16 sequences were replaced during import.",
                1,
                None,
            ));
        }
        return issues;
    }
    if utf16 {
        issues.push(issue(
            "encoding_utf16",
            "info",
            format!(
                "The FDX file uses UTF-16 {}-endian encoding.",
                if big_endian { "big" } else { "little" }
            ),
            1,
            None,
        ));
        if utf16_has_invalid_units(body, big_endian) {
            issues.push(issue(
                "encoding_lossy",
                "warning",
                "Invalid UTF-16 sequences were replaced during import.",
                1,
                None,
            ));
        }
        return issues;
    }

    if let Some(body) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        if std::str::from_utf8(body).is_err() {
            issues.push(issue(
                "encoding_lossy",
                "warning",
                "Invalid UTF-8 bytes were replaced during import.",
                1,
                None,
            ));
        }
    } else if let Some(encoding) = declared_legacy_encoding(bytes) {
        let decoded_as = if matches!(encoding.as_str(), "windows-1252" | "cp1252") {
            "Windows-1252"
        } else {
            "ISO-8859-1"
        };
        issues.push(issue(
            "encoding_legacy",
            "info",
            format!("The XML declaration names {encoding}; the file was decoded as {decoded_as}."),
            1,
            None,
        ));
    } else if std::str::from_utf8(bytes).is_err() {
        issues.push(issue(
            "encoding_windows_1252",
            "info",
            "The file is not valid UTF-8; non-UTF-8 bytes were decoded with the Windows-1252 fallback.",
            1,
            None,
        ));
    }
    issues
}

/// Reads FDX text and reports features that are inferred, flattened, or need attention.
pub fn read_with_report(s: &str) -> Result<FdxReadResult> {
    let (root, repaired_elements) = xml::parse_with_report(s)?;
    read_tree(root, repaired_elements)
}

fn read_tree(mut root: Node, repaired_elements: usize) -> Result<FdxReadResult> {
    let revision6 = root.attr("Version") == Some(version13::REVISION);
    let duplicate_uuids = if revision6 {
        version13::duplicate_paragraph_ids(&root)
    } else {
        0
    };
    // The private extension seeds Scrupulous-specific fields. The native Content and
    // production data below supply the current screenplay after edits by an FDX application.
    let mut metadata_warning = None;
    let mut native_ids = BTreeMap::new();
    let mut saved_note_ids = BTreeMap::new();
    let metadata = root.child("ScriptCraftData").and_then(|node| {
        match interchange::read_private_data(node) {
            Ok(data) => {
                native_ids = data.fdx_paragraph_uuids;
                saved_note_ids = data.fdx_note_ids;
                Some(data.document)
            }
            Err(error) => {
                metadata_warning = Some(issue(
                    "unreadable_scrupulous_metadata",
                    "warning",
                    format!("Imported the native screenplay. Scrupulous metadata could not be recovered ({error})."),
                    1,
                    None,
                ));
                None
            }
        }
    });
    if let Some(content) = root.elements_mut().find(|node| node.name == "Content") {
        production::expand_omissions(content);
    }
    if revision6 {
        version13::complete_import_presets(&mut root);
    }
    let hidden_types = hidden_element_types(&root);
    if let Some(content) = root.elements_mut().find(|node| node.name == "Content") {
        mark_hidden_paragraphs(content, &hidden_types);
    }
    let mut nodes = Vec::new();
    script_nodes(
        root.child("Content")
            .ok_or_else(|| invalid("missing Content"))?,
        &mut nodes,
        false,
    );
    if nodes.len() > scrupulous_studio_doc::MAX_PARAGRAPHS {
        return Err(invalid("too many script paragraphs"));
    }
    let mut definitions = element_settings(&root);
    let inferred_custom_types = infer_custom_elements(&mut definitions, &nodes);
    // Scrupulous IDs bind the private data. Final Draft 13's paragraph UUIDs can
    // restore the bindings when an editor removes the private paragraph attributes.
    let mut issues = import_issues(&root, &nodes, &definitions, &inferred_custom_types);
    issues.extend(metadata_warning);
    if duplicate_uuids > 0 {
        issues.push(issue(
            "duplicate_fdx13_paragraph_ids",
            "warning",
            format!("{duplicate_uuids} Final Draft 13 paragraphs reuse a native ID. Export assigns a distinct ID to each repeated paragraph."),
            duplicate_uuids,
            None,
        ));
    }
    if repaired_elements > 0 {
        issues.push(repaired_xml_issue(repaired_elements));
    }
    let mut used = BTreeSet::new();
    let mut next = metadata.as_ref().map_or(1, |d| d.next_id);
    let mut source_ids = Vec::with_capacity(nodes.len());
    let mut invalid_ids = 0;
    let mut first_invalid_id = None;
    for (index, (n, _)) in nodes.iter().enumerate() {
        let mut source_id = None;
        if let Some(s) = n.attr("ScriptCraftId") {
            if let Ok(id) = s.parse::<Id>()
                && id > 0
                && id < Id::MAX
                && used.insert(id)
            {
                next = next.max(id + 1);
                source_id = Some(id);
            } else {
                invalid_ids += 1;
                first_invalid_id.get_or_insert(index + 1);
            }
        }
        source_ids.push(source_id);
    }
    if revision6
        && !native_ids.is_empty()
        && let Some(saved) = &metadata
    {
        let saved_ids: BTreeSet<_> = saved.paragraphs.iter().map(|p| p.id).collect();
        let mut unique = BTreeSet::new();
        let mut duplicates = BTreeSet::new();
        for uuid in nodes.iter().filter_map(|(node, _)| node.attr("id")) {
            if !unique.insert(uuid) {
                duplicates.insert(uuid);
            }
        }
        for ((node, _), binding) in nodes.iter().zip(&mut source_ids) {
            if binding.is_none()
                && node.attr("ScriptCraftId").is_none()
                && let Some(uuid) = node.attr("id")
                && !duplicates.contains(uuid)
                && let Some(&id) = native_ids.get(uuid)
                && saved_ids.contains(&id)
                && used.insert(id)
            {
                *binding = Some(id);
            }
        }
    }
    if invalid_ids > 0 {
        issues.push(issue(
            "invalid_fdx_paragraph_ids",
            "warning",
            format!("Assigned new Scrupulous IDs to {invalid_ids} paragraph(s) with invalid or duplicated IDs."),
            invalid_ids,
            first_invalid_id,
        ));
    }
    let old: BTreeMap<_, _> = metadata
        .as_ref()
        .map(|d| d.paragraphs.iter().map(|p| (p.id, p.clone())).collect())
        .unwrap_or_default();
    let mut paragraphs = Vec::new();
    for ((n, dual), source_id) in nodes.iter().zip(source_ids) {
        let id = if let Some(id) = source_id {
            id
        } else {
            let id = next;
            next = next
                .checked_add(1)
                .ok_or_else(|| invalid("identifier limit"))?;
            id
        };
        let mut p = paragraph(n, id, *dual);
        let name = p
            .definition
            .clone()
            .or_else(|| n.attr("Type").map(str::to_owned))
            .unwrap_or_else(|| p.kind.label().to_owned());
        if let Some(def) = definitions.iter().find(|d| d.name == name)
            && (p.definition.is_some()
                || !Element::EDITABLE
                    .iter()
                    .any(|kind| kind.label() == name.as_str())
                    && !matches!(p.kind, Element::Centered | Element::PageBreak))
        {
            p.definition = Some(name.clone());
            p.kind = def.kind();
        }
        if hidden_types.contains(&name) {
            if definitions.iter().any(|definition| definition.name == name) {
                p.definition = Some(name.clone());
            }
            if p.kind != Element::Section {
                p.kind = Element::Synopsis;
            }
        }
        let baseline_definition = definitions
            .iter()
            .find(|definition| definition.name == name)
            .or_else(|| {
                definitions
                    .iter()
                    .find(|definition| definition.name == p.kind.label())
            });
        let inherited = baseline_definition.map_or_else(TextStyle::default, |def| def.style);
        p.style = paragraph_style(n, inherited);
        p.style_ranges = read_style_ranges(n, inherited, p.style);
        p.style_override = p.style != inherited || !p.style_ranges.is_empty();
        p.format_override =
            paragraph_format_override(n, baseline_definition, hidden_types.contains(&name));
        if let Some(saved) = old.get(&id) {
            // Native metadata complements standard FDX fields: keep Scrupulous-only state,
            // but let a real edit made in another FDX editor replace native synopsis/color data.
            let native_scene_properties = n.child("SceneProperties");
            let native_synopsis = native_scene_properties.is_some_and(|properties| {
                properties.attr("Title").is_some() || properties.child("Summary").is_some()
            });
            let native_color = native_scene_properties
                .and_then(|properties| properties.attr("Color"))
                .and_then(production::parse_color)
                .is_some();
            if !native_synopsis {
                p.synopsis = saved.synopsis.clone();
            }
            if !native_color {
                p.color = saved.color;
            }
            p.omitted |= saved.omitted;
            p.subtitle_timing = saved.subtitle_timing;
            p.revision_ranges = saved.revision_ranges.clone();
            p.deletion_marks = saved.deletion_marks.clone();
            p.revision = saved.revision;
            let saved_matches_runs = saved.text == p.text
                && p.text.chars().enumerate().all(|(index, _)| {
                    TextStyleRange::at(&p.style_ranges, index).unwrap_or(p.style)
                        == TextStyleRange::at(&saved.style_ranges, index).unwrap_or(saved.style)
                });
            if saved_matches_runs {
                p.style = saved.style;
                p.style_ranges = saved.style_ranges.clone();
                p.style_override = saved.style_override;
            }
            if p.kind == Element::Dialogue {
                p.alternate_dialogue = saved.alternate_dialogue.clone();
                p.sync_alternate_dialogue();
            }
            if p.format_override.is_none() {
                p.format_override = saved.format_override.clone();
            }
        }
        paragraphs.push(p);
    }
    let paragraph_ids: Vec<Id> = paragraphs.iter().map(|p| p.id).collect();
    if paragraphs.is_empty() {
        paragraphs.push(Paragraph::new(next, Element::Action, ""));
        next = next
            .checked_add(1)
            .ok_or_else(|| invalid("identifier limit"))?;
    }
    let native_only = metadata.is_none();
    let mut d = metadata.unwrap_or_default();
    d.element_definitions = definitions;
    if native_only
        && let Some(heading) = d
            .element_definitions
            .iter()
            .find(|def| def.name == "Scene Heading")
    {
        d.writer_preferences.bold_scene_headings = heading.style.bold;
        d.writer_preferences.underline_scene_headings = heading.style.underline;
        if matches!(heading.space_before, 1.0 | 2.0) {
            d.writer_preferences.scene_heading_spacing = heading.space_before as u8;
        }
    }
    let mut invalid_smart_type_separators = Vec::new();
    let mut invalid_smart_type_items = 0;
    if let Some(node) = root.child("SmartType") {
        for category in SmartCategory::ALL {
            let (container, item) = category.xml();
            if let Some(list) = node.child(container) {
                let (values, invalid) = normalize_smart_type_items(
                    list.elements().filter(|n| n.name == item).map(Node::text),
                );
                *d.smart_types.list_mut(category) = values;
                invalid_smart_type_items += invalid;
                if let Some(separator) = list.attr("Separator") {
                    if matches!(category, SmartCategory::SceneIntros | SmartCategory::Times) {
                        if separator.trim().is_empty()
                            || separator.len() > 16
                            || separator.contains(['\n', '\0'])
                        {
                            invalid_smart_type_separators.push(container);
                        } else if category == SmartCategory::SceneIntros {
                            d.smart_types.intro_separator = separator.into();
                        } else {
                            d.smart_types.time_separator = separator.into();
                        }
                    }
                }
            }
        }
    }
    if invalid_smart_type_items > 0 {
        issues.push(issue(
            "invalid_smart_type_items",
            "warning",
            format!(
                "{invalid_smart_type_items} SmartType entries were normalized or skipped for editing and FDX export."
            ),
            invalid_smart_type_items,
            None,
        ));
    }
    if !invalid_smart_type_separators.is_empty() {
        let lists = invalid_smart_type_separators.join(" and ");
        issues.push(issue(
            "invalid_smart_type_separator",
            "warning",
            format!(
                "The {lists} separator(s) are empty or invalid for editing and were normalized to Scrupulous defaults for import and FDX export."
            ),
            invalid_smart_type_separators.len(),
            None,
        ));
    }
    d.paragraphs = paragraphs;
    d.next_id = d.next_id.max(next);
    let (title, has_title_content) = title(&root);
    let included = has_title_content
        || (root.child("TitlePage").is_some() && !native_only && d.include_title_page);
    if has_title_content {
        let image = d.title_page.image.take();
        d.title_page = title;
        d.title_page.image = image;
    }
    d.include_title_page = included;
    d.paper = paper(&root);
    d.show_scene_numbers = numbers(&root);
    // TargetScriptLength is a plain FDX field. Some version 12 files omit it,
    // but still import it when another editor has written it there.
    let page_goal = version13::page_goal(&root);
    if let Some(goal) = page_goal {
        d.page_goal = goal;
    }
    editor_state::read(&root, &mut d, &mut issues);
    production::read(&root, &mut d, &nodes)?;
    read_header_and_footer(&root, &mut d, !native_only);
    read_mores_and_continueds(&root, &mut d);
    spelling::read(&root, &mut d);
    let note_bindings = notes::read(&root, &nodes, &mut d, &mut issues, &saved_note_ids)?;
    tags::read(&root, &nodes, &mut d, &mut issues)?;
    if revision6 {
        notes::bind(&mut root, &note_bindings);
    }
    if native_only {
        d.scene_numbers_locked = d
            .paragraphs
            .iter()
            .any(|p| p.kind == Element::SceneHeading && p.scene_number.is_some());
    }
    let ids: BTreeSet<_> = d.paragraphs.iter().map(|p| p.id).collect();
    let scenes: BTreeSet<_> = d
        .paragraphs
        .iter()
        .filter(|p| p.kind == Element::SceneHeading)
        .map(|p| p.id)
        .collect();
    d.notes.retain(|n| ids.contains(&n.paragraph));
    d.tags.retain(|t| ids.contains(&t.paragraph));
    d.production.retain(|id, _| scenes.contains(id));
    d.scene_mappings.retain(|id, _| scenes.contains(id));
    d.schedule.retain(|r| match r {
        scrupulous_studio_doc::ScheduleEntry::Scene { scene, .. } => scenes.contains(scene),
        _ => true,
    });
    for b in &mut d.beats {
        if b.scene.is_some_and(|id| !scenes.contains(&id)) {
            b.scene = None;
        }
    }
    // Keep native nodes and their stable paragraph bindings for later export. The private
    // extension is regenerated from the current model so retained XML carries one copy of it.
    root.children
        .retain(|c| !matches!(c, Child::Element(n) if n.name == "ScriptCraftData"));
    let mut xml = String::new();
    root.serialize(&mut xml);
    d.fdx_source = Some(FdxSource {
        xml: xml.into(),
        paragraph_ids: paragraph_ids.into(),
        has_page_goal: page_goal.is_some(),
        editable_emphasis: false,
    });
    d.validate()?;
    Ok(FdxReadResult {
        document: d,
        issues,
    })
}

/// Reads FDX bytes with encoding detection and structured import issues.
pub fn read_bytes(bytes: &[u8]) -> Result<FdxReadResult> {
    if bytes.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
        return Err(invalid("file exceeds 16 MiB"));
    }
    let text = decode_fdx_bytes(bytes);
    let mut result = read_with_report(&text)?;
    let mut issues = encoding_issues(bytes);
    issues.append(&mut result.issues);
    result.issues = issues;
    Ok(result)
}

/// Reads an FDX string, discarding import diagnostics for compatibility.
pub fn read(s: &str) -> Result<Document> {
    read_with_report(s).map(|result| result.document)
}

/// Reports source features that are flattened while importing an FDX file.
pub fn conversion_limits(s: &str) -> Result<Vec<String>> {
    Ok(read_with_report(s)?
        .issues
        .into_iter()
        .map(|issue| issue.message)
        .collect())
}

fn style_name(s: &TextStyle) -> String {
    let mut parts = Vec::new();
    if s.bold {
        parts.push("Bold");
    }
    if s.italic {
        parts.push("Italic");
    }
    if s.underline {
        parts.push("Underline");
    }
    if s.strikethrough {
        parts.push("Strikeout");
    }
    parts.join("+")
}
fn merge_style_tokens(source: &str, style: &TextStyle, uppercase: Option<bool>) -> String {
    let mut merged = style_name(style);
    let mut append = |token: &str| {
        if !merged.is_empty() {
            merged.push('+');
        }
        merged.push_str(token);
    };
    if uppercase == Some(true) {
        append("AllCaps");
    }
    for token in source
        .split(['+', ' ', ','])
        .filter(|token| !token.is_empty())
    {
        if !(uppercase.is_some() && token.eq_ignore_ascii_case("AllCaps"))
            && !EDITABLE_STYLE_TOKENS
                .iter()
                .any(|known| token.eq_ignore_ascii_case(known))
        {
            append(token);
        }
    }
    merged
}
fn text_node(text: &str, s: &TextStyle) -> Node {
    let mut n = Node::new("Text");
    if *s != TextStyle::default() {
        n.set("Style", style_name(s));
    }
    n.children.push(Child::Text(text.into()));
    n
}
fn write_style_runs(n: &mut Node, p: &Paragraph, inherited: TextStyle) {
    let mut offsets = p
        .text
        .char_indices()
        .map(|(byte, _)| byte)
        .collect::<Vec<_>>();
    offsets.push(p.text.len());
    let mut push = |start: usize, end: usize, style: TextStyle| {
        let mut run = text_node(&p.text[offsets[start]..offsets[end]], &TextStyle::default());
        if style != inherited {
            run.set("Style", style_name(&style));
        }
        n.children.push(Child::Element(run));
    };
    let mut start = 0;
    for range in &p.style_ranges {
        if start < range.start {
            push(start, range.start, p.style);
        }
        push(range.start, range.end, range.style);
        start = range.end;
    }
    if start < offsets.len() - 1 || p.text.is_empty() {
        push(start, offsets.len() - 1, p.style);
    }
}

fn patch_style_runs(n: &mut Node, p: &Paragraph, inherited: TextStyle) {
    let style_at = |offset| TextStyleRange::at(&p.style_ranges, offset).unwrap_or(p.style);
    let mut offset = 0;
    let mut children = Vec::new();
    for child in std::mem::take(&mut n.children) {
        let Child::Element(run) = &child else {
            children.push(child);
            continue;
        };
        if run.name != "Text" {
            children.push(child);
            continue;
        }
        let value = run.text();
        let run_len = value.len();
        let source = run.attr("Style").unwrap_or("");
        let source_style = run.attr("Style").map_or(inherited, style);
        let mut start_byte = 0;
        let mut current = style_at(offset);
        let mut append = |value: &str, desired: TextStyle| {
            let mut part = if value.len() == run_len {
                run.clone()
            } else {
                Node {
                    name: "Text".into(),
                    attrs: run.attrs.clone(),
                    children: vec![Child::Text(value.into())],
                }
            };
            if desired != source_style {
                part.set("Style", merge_style_tokens(source, &desired, None));
            }
            children.push(Child::Element(part));
        };
        for (byte, _) in value.char_indices() {
            let desired = style_at(offset);
            if desired != current {
                append(&value[start_byte..byte], current);
                start_byte = byte;
                current = desired;
            }
            offset += 1;
        }
        append(&value[start_byte..], current);
    }
    n.children = children;
}
/// A text substitution in Unicode scalar offsets, relative to the current document.
pub struct TextEdit {
    pub paragraph: Id,
    pub start: usize,
    pub end: usize,
    pub replacement: String,
}
/// Preserve imported run styling around a batch of separate substitutions.
/// Call before editing document text; this updates only the retained FDX source.
pub fn preserve_text_edits(d: &mut Document, edits: &[TextEdit]) -> Result<()> {
    let Some(source) = &d.fdx_source else {
        return Ok(());
    };
    let mut grouped: BTreeMap<Id, Vec<&TextEdit>> = BTreeMap::new();
    for edit in edits {
        grouped.entry(edit.paragraph).or_default().push(edit);
    }
    for (id, group) in &mut grouped {
        group.sort_by_key(|e| e.start);
        let len = d
            .paragraph(*id)
            .ok_or_else(|| invalid("edited paragraph not found"))?
            .text
            .chars()
            .count();
        let mut end = 0;
        for edit in group.iter() {
            if edit.start < end || edit.start > edit.end || edit.end > len {
                return Err(invalid("invalid or overlapping text edits"));
            }
            end = edit.end;
        }
    }
    let mut root = xml::parse(&source.xml)?;
    let native_notes = root
        .child("ScriptNotes")
        .is_some_and(|table| table.child("ScriptNote").is_some());
    let native_selection = editor_state::has_selection(&root);
    let native_production = production::has_text_anchors(&root);
    let source_paragraphs = |content: &Node| {
        let mut nodes = Vec::new();
        script_nodes(content, &mut nodes, false);
        source
            .paragraph_ids
            .iter()
            .zip(nodes)
            .map(|(&id, (node, dual))| paragraph(node, id, dual))
            .collect::<Vec<_>>()
    };
    let mut index = 0;
    fn visit(
        d: &Document,
        node: &mut Node,
        ids: &[Id],
        index: &mut usize,
        edits: &BTreeMap<Id, Vec<&TextEdit>>,
        editable_emphasis: bool,
    ) -> Result<()> {
        use scrupulous_studio_doc::emphasis;
        for child in node.elements_mut() {
            if child.name == "DualDialogue" {
                visit(d, child, ids, index, edits, editable_emphasis)?;
            } else if child.name == "Paragraph" {
                if child.child("DualDialogue").is_some() {
                    for group in child.elements_mut().filter(|n| n.name == "DualDialogue") {
                        visit(d, group, ids, index, edits, editable_emphasis)?;
                    }
                } else {
                    let id = *ids
                        .get(*index)
                        .ok_or_else(|| invalid("FDX paragraph bindings disagree"))?;
                    *index += 1;
                    if let Some(group) = edits.get(&id) {
                        let p = d
                            .paragraph(id)
                            .ok_or_else(|| invalid("edited paragraph not found"))?;
                        // Bring prior user edits into the baseline before applying each rename.
                        let marked = (editable_emphasis && emphasis::may_contain(&p.text))
                            .then(|| emphasis::styled_chars(&p.text));
                        let mut value: Vec<char> = match &marked {
                            Some(chars) => chars.iter().map(|item| item.character).collect(),
                            None => p.text.chars().collect(),
                        };
                        let printable = value.iter().collect::<String>();
                        if text(child) != printable {
                            patch_text(child, &printable);
                        }
                        let offset = |source| match &marked {
                            Some(chars) => chars.partition_point(|item| item.source < source),
                            None => source,
                        };
                        for edit in group.iter().rev() {
                            let replacement = if editable_emphasis {
                                emphasis::plain_text(&edit.replacement)
                            } else {
                                edit.replacement.clone()
                            };
                            value.splice(offset(edit.start)..offset(edit.end), replacement.chars());
                            patch_text(child, &value.iter().collect::<String>());
                        }
                    }
                }
            }
        }
        Ok(())
    }
    let Some(Child::Element(content)) = root
        .children
        .iter_mut()
        .find(|c| matches!(c, Child::Element(n) if n.name == "Content"))
    else {
        return Err(invalid("missing Content"));
    };
    let old_paragraphs =
        (native_notes || native_selection || native_production).then(|| source_paragraphs(content));
    let old_locations = old_paragraphs
        .as_ref()
        .map(|paragraphs| positions::locations(Some(content), paragraphs));
    visit(
        d,
        content,
        &source.paragraph_ids,
        &mut index,
        &grouped,
        source.editable_emphasis,
    )?;
    if index != source.paragraph_ids.len() {
        return Err(invalid("FDX paragraph bindings disagree"));
    }
    if let Some(old_locations) = old_locations {
        let paragraphs = source_paragraphs(content);
        let new_locations = positions::locations(Some(content), &paragraphs);
        if native_production {
            production::relocate(&mut root, &old_locations, &new_locations);
        }
        if native_selection {
            editor_state::relocate(
                &mut root,
                &mut d.saved_cursor_position,
                &old_locations,
                &new_locations,
            );
        }
        if native_notes {
            let unmapped = root
                .elements_mut()
                .find(|node| node.name == "ScriptNotes")
                .map(|table| notes::relocate(table, &old_locations, &new_locations))
                .unwrap_or_default();
            notes::write_unanchored(&mut root, unmapped);
        }
    }
    let mut xml = String::new();
    root.serialize(&mut xml);
    if let Some(source) = &mut d.fdx_source {
        source.xml = xml.into();
    }
    Ok(())
}
// Preserve existing run attributes around an edit. Inserted text inherits the run
// at the insertion point; unchanged prefix/suffix runs keep their native styling.
fn patch_text(n: &mut Node, new: &str) {
    let old: Vec<char> = text(n).chars().collect();
    let new: Vec<char> = new.chars().collect();
    let prefix = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let suffix = old[prefix..]
        .iter()
        .rev()
        .zip(new[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let end = old.len() - suffix;
    let replacement: String = new[prefix..new.len() - suffix].iter().collect();
    let mut offset = 0;
    let mut inserted = false;
    let mut count = 0;
    for run in n.elements_mut().filter(|n| n.name == "Text") {
        count += 1;
        let previous = run.text();
        let len = previous.chars().count();
        let stop = offset + len;
        let mut value = String::new();
        if offset < prefix {
            value.extend(old[offset..stop.min(prefix)].iter());
        }
        if !inserted && prefix >= offset && (prefix < stop || stop == old.len()) {
            value.push_str(&replacement);
            inserted = true;
        }
        if stop > end {
            value.extend(old[offset.max(end)..stop].iter());
        }
        if value != previous {
            // Final Draft recalculates this spelling adornment for the new text.
            if run.attr("AdornmentStyle") == Some("-1") {
                run.remove("AdornmentStyle");
            }
            run.children = vec![Child::Text(value)];
        }
        offset = stop;
    }
    if count == 0 {
        let mut children = Vec::new();
        let mut inserted = false;
        for child in std::mem::take(&mut n.children) {
            match child {
                Child::Text(_) if !inserted => {
                    if !new.is_empty() {
                        children.push(Child::Element(text_node(
                            &new.iter().collect::<String>(),
                            &TextStyle::default(),
                        )));
                    }
                    inserted = true;
                }
                Child::Text(_) => {}
                other => children.push(other),
            }
        }
        if !inserted && !new.is_empty() {
            children.push(Child::Element(text_node(
                &new.iter().collect::<String>(),
                &TextStyle::default(),
            )));
        }
        n.children = children;
    }
}
fn sync_scaled_attr(
    node: &mut Node,
    name: &str,
    before: Option<i32>,
    after: Option<i32>,
    scale: f32,
) {
    if before == after {
        return;
    }
    if let Some(value) = after {
        node.set(name, (value as f32 / scale).to_string());
    } else {
        node.remove(name);
    }
}
fn replace_text_children(n: &mut Node, value: &str) {
    let mut inserted = false;
    let mut children = Vec::new();
    for child in std::mem::take(&mut n.children) {
        match child {
            Child::Text(_) if !inserted => {
                children.push(Child::Text(value.to_owned()));
                inserted = true;
            }
            Child::Text(_) => {}
            other => children.push(other),
        }
    }
    if !inserted && !value.is_empty() {
        children.insert(0, Child::Text(value.to_owned()));
    }
    n.children = children;
}
fn replace_summary_text(n: &mut Node, value: &str) {
    if n.elements().any(|child| child.name == "Paragraph") {
        n.children.retain(|child| {
            !matches!(child, Child::Text(_))
                && !matches!(child, Child::Element(node) if node.name == "Paragraph")
        });
        for line in value.split('\n') {
            let mut paragraph = Node::new("Paragraph");
            paragraph.set("Type", "General");
            paragraph
                .children
                .push(Child::Element(text_node(line, &TextStyle::default())));
            n.children.push(Child::Element(paragraph));
        }
    } else if n.elements().any(|child| child.name == "Text") {
        let mut replaced = false;
        let mut children = Vec::new();
        for child in std::mem::take(&mut n.children) {
            match child {
                Child::Element(mut run) if run.name == "Text" => {
                    if !replaced {
                        run.children = vec![Child::Text(value.to_owned())];
                        children.push(Child::Element(run));
                        replaced = true;
                    }
                }
                other => children.push(other),
            }
        }
        n.children = children;
    } else {
        replace_text_children(n, value);
    }
}
fn patch_para(
    d: &Document,
    p: &Paragraph,
    original: Option<(&Node, bool)>,
    old_definitions: &[scrupulous_studio_doc::ElementDefinition],
) -> Node {
    let baseline = original.map(|(node, dual)| {
        let mut before = paragraph(node, p.id, dual);
        let name = before.definition.as_deref().or(node.attr("Type"));
        let definition = old_definitions
            .iter()
            .find(|def| Some(def.name.as_str()) == name)
            .or_else(|| {
                old_definitions
                    .iter()
                    .find(|def| def.name == before.kind.label())
            });
        let inherited = definition.map_or_else(TextStyle::default, |def| def.style);
        before.style = paragraph_style(node, inherited);
        before.style_ranges = read_style_ranges(node, inherited, before.style);
        before.format_override = paragraph_format_override(node, definition, false);
        before
    });
    let mut n = original
        .map(|(n, _)| n.clone())
        .unwrap_or_else(|| Node::new("Paragraph"));
    n.set("ScriptCraftId", p.id.to_string());
    if let Some(name) = &p.definition {
        n.set("ScriptCraftDefinition", name);
        n.set("Type", name);
    } else {
        n.remove("ScriptCraftDefinition");
    }
    if p.definition.is_none()
        && baseline
            .as_ref()
            .is_none_or(|b| p.kind != b.kind || b.definition != p.definition)
    {
        n.set(
            "Type",
            match p.kind {
                Element::Centered | Element::PageBreak => "General",
                Element::Section => "Outline 1",
                Element::Synopsis => "Outline Body",
                _ => p.kind.label(),
            },
        );
        n.remove("ScriptCraftElement");
        n.remove("Alignment");
        if p.kind == Element::Centered {
            n.set("Alignment", "Center");
        }
        if matches!(
            p.kind,
            Element::Section | Element::Synopsis | Element::PageBreak
        ) {
            n.set("ScriptCraftElement", format!("{:?}", p.kind));
        }
        if p.kind == Element::PageBreak {
            n.set("StartsNewPage", "Yes");
        }
    }
    if p.kind == Element::SceneHeading {
        let mut sp = n.child("SceneProperties").cloned().unwrap_or_else(|| {
            let mut sp = Node::new("SceneProperties");
            sp.put(Node::new("SceneArcBeats"));
            sp
        });
        if baseline
            .as_ref()
            .is_none_or(|before| before.synopsis != p.synopsis)
        {
            let summary_field = sp.child("Summary").is_some();
            if summary_field {
                if p.synopsis.is_empty() {
                    if let Some(summary) = sp.elements_mut().find(|node| node.name == "Summary") {
                        replace_summary_text(summary, "");
                    }
                } else {
                    let mut summary = sp
                        .child("Summary")
                        .cloned()
                        .unwrap_or_else(|| Node::new("Summary"));
                    replace_summary_text(&mut summary, &p.synopsis);
                    sp.put(summary);
                }
            } else if p.synopsis.is_empty() {
                sp.remove("Title");
            } else {
                sp.set("Title", &p.synopsis);
            }
        }
        if baseline
            .as_ref()
            .is_none_or(|before| before.color != p.color)
            && (baseline.is_some() || p.color != scrupulous_studio_doc::Color::default())
        {
            if p.color == scrupulous_studio_doc::Color::default() {
                sp.remove("Color");
            } else {
                sp.set("Color", production::encoded_color(p.color));
            }
        }
        if baseline
            .as_ref()
            .is_some_and(|before| before.scene_number != p.scene_number)
        {
            sp.remove("Number");
        }
        n.put(sp);
    } else {
        n.children
            .retain(|c| !matches!(c, Child::Element(n) if n.name == "SceneProperties"));
    }
    if baseline
        .as_ref()
        .is_none_or(|b| p.scene_number != b.scene_number)
    {
        if let Some(number) = &p.scene_number {
            n.set("Number", number);
        } else {
            n.remove("Number");
        }
    }
    let inherited = d.element_format_ref(p).style;
    if original.is_none() && !p.style_ranges.is_empty() {
        write_style_runs(&mut n, p, inherited);
    } else {
        if baseline.as_ref().is_none_or(|b| p.text != b.text) || direct_text(&n).is_some() {
            patch_text(&mut n, &p.text);
        }
        if baseline
            .as_ref()
            .is_none_or(|b| p.style != b.style || p.style_ranges != b.style_ranges)
        {
            patch_style_runs(&mut n, p, inherited);
        }
    }
    let before_format = baseline
        .as_ref()
        .and_then(|before| before.format_override.as_ref())
        .cloned()
        .unwrap_or_default();
    let after_format = p.format_override.clone().unwrap_or_default();
    if before_format.alignment != after_format.alignment {
        if let Some(alignment) = after_format.alignment {
            n.set(
                "Alignment",
                match alignment {
                    TitleAlignment::Left => "Left",
                    TitleAlignment::Center => "Center",
                    TitleAlignment::Right => "Right",
                    TitleAlignment::Justify => "Full",
                },
            );
        } else {
            n.remove("Alignment");
        }
    }
    sync_scaled_attr(
        &mut n,
        "FirstIndent",
        before_format.first_indent_milli_inches,
        after_format.first_indent_milli_inches,
        1000.0,
    );
    sync_scaled_attr(
        &mut n,
        "LeftIndent",
        before_format.left_indent_milli_inches,
        after_format.left_indent_milli_inches,
        1000.0,
    );
    sync_scaled_attr(
        &mut n,
        "RightIndent",
        before_format.right_indent_milli_inches,
        after_format.right_indent_milli_inches,
        1000.0,
    );
    sync_scaled_attr(
        &mut n,
        "SpaceBefore",
        before_format.space_before_centi_points,
        after_format.space_before_centi_points,
        100.0,
    );
    if before_format.spacing_hundredths != after_format.spacing_hundredths {
        if let Some(value) = after_format.spacing_hundredths {
            n.set("Spacing", (f32::from(value) / 100.0).to_string());
        } else {
            n.remove("Spacing");
        }
    }
    if before_format.starts_new_page != after_format.starts_new_page {
        if let Some(value) = after_format.starts_new_page {
            n.set("StartsNewPage", if value { "Yes" } else { "No" });
        } else {
            n.remove("StartsNewPage");
        }
    }
    if p.revision.is_some() || !p.revision_ranges.is_empty() {
        n.remove("RevisionID");
    }
    notes::strip_inline_notes(&mut n);
    production::patch_runs(d, p, &mut n);
    n
}
fn font(n: &mut Node, preserve_font: bool) {
    // The editor panel and title page have independent typography. Keep explicit
    // font choices, while normalizing Final Draft's screenplay Courier family.
    let preserve_font = preserve_font || matches!(n.name.as_str(), "ScriptPanel" | "TitlePage");
    if !preserve_font && n.attr("Font") == Some("Courier Final Draft") {
        n.set("Font", "Courier Prime");
    }
    for child in n.elements_mut() {
        font(child, preserve_font);
    }
}
fn read_header_and_footer(root: &Node, d: &mut Document, has_metadata: bool) {
    if let Some(hf) = root.child("HeaderAndFooter") {
        d.header_footer.show_header = hf.attr("HeaderVisible") != Some("No");
        d.header_footer.header_first_page = hf.attr("HeaderFirstPage") == Some("Yes");
        d.header_footer.show_footer = hf.attr("FooterVisible") == Some("Yes");
        d.header_footer.footer_first_page = hf.attr("FooterFirstPage") != Some("No");
        if let Some(sp) = hf.attr("StartingPage").and_then(|s| s.parse::<u32>().ok()) {
            d.header_footer.starting_page = sp;
        }

        for (name, template) in [
            ("Header", &mut d.header_footer.header),
            ("Footer", &mut d.header_footer.footer),
        ] {
            if let Some(container) = hf.child(name) {
                let native = parse_header_or_footer_container(container);
                if !has_metadata
                    || (native != *template
                        && native
                            != parse_header_or_footer_container(&build_header_or_footer_container(
                                name, template,
                            )))
                {
                    *template = native;
                }
            }
        }
    }
}

fn parse_header_or_footer_container(container: &Node) -> String {
    let paras: Vec<&Node> = container
        .elements()
        .filter(|n| n.name == "Paragraph")
        .collect();
    if paras.is_empty() {
        return String::new();
    }
    if paras.len() == 1 {
        let p = paras[0];
        let raw = parse_header_paragraph(p);
        if raw.trim().is_empty() {
            return String::new();
        }
        if raw.contains('\t') {
            return raw;
        }
        if p.attr("Alignment") == Some("Right") {
            return format!("\t\t{raw}");
        }
        if p.attr("Alignment") == Some("Center") {
            return format!("\t{raw}");
        }
        return raw;
    }
    let mut zones: [Vec<String>; 3] = Default::default();
    for p in paras {
        let s = parse_header_paragraph(p);
        let zone = match p.attr("Alignment") {
            Some("Right") => 2,
            Some("Center") => 1,
            _ => 0,
        };
        zones[zone].push(s);
    }
    let [left, center, right] = zones.map(|lines| lines.join("\n"));
    if [&left, &center, &right]
        .into_iter()
        .all(|zone| zone.trim().is_empty())
    {
        return String::new();
    }
    if !center.is_empty() || !right.is_empty() {
        format!("{left}\t{center}\t{right}")
    } else {
        left
    }
}

fn parse_header_paragraph(p: &Node) -> String {
    if let Some(text) = direct_text(p)
        && p.child("DynamicLabel").is_none()
    {
        return text;
    }
    let mut out = String::new();
    for child in &p.children {
        match child {
            Child::Element(elem) => {
                if elem.name == "Text" {
                    out.push_str(&elem.text());
                } else if elem.name == "DynamicLabel" {
                    let label_type = elem.attr("Type").unwrap_or("");
                    match label_type {
                        "Page #" | "Page" => out.push_str("{{Page}}"),
                        "Collated Revisions" => out.push_str("{{Collated Revisions}}"),
                        "Active Revision" => out.push_str("{{Active Revision}}"),
                        "Last Revised" | "Date" => out.push_str("{{Date}}"),
                        "Time" => out.push_str("{{Time}}"),
                        "Scene" => out.push_str("{{Scene}}"),
                        "Label" => out.push_str("{{Label}}"),
                        "File Name" => out.push_str("{{File Name}}"),
                        "Title" => out.push_str("{{Title}}"),
                        other => {
                            if !other.is_empty() {
                                out.push_str(&format!("{{{{{other}}}}}"));
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn read_mores_and_continueds(root: &Node, d: &mut Document) {
    if let Some(mc) = root.child("MoresAndContinueds") {
        if let Some(font) = mc
            .child("FontSpec")
            .and_then(|spec| spec.attr("Font"))
            .filter(|font| !font.trim().is_empty())
        {
            d.more_continues.font_family = font.into();
        }
        if let Some(db) = mc.child("DialogueBreaks") {
            d.more_continues.automatic_character_continued =
                db.attr("AutomaticCharacterContinueds") != Some("No");
            d.more_continues.dialogue_more = db.attr("BottomOfPage") != Some("No");
            if let Some(s) = db.attr("DialogueBottom") {
                d.more_continues.dialogue_more_text = s.into();
            }
            d.more_continues.dialogue_continued = db.attr("TopOfNext") != Some("No");
            if let Some(s) = db.attr("DialogueTop") {
                d.more_continues.dialogue_continued_text = s.into();
            }
        }
        if let Some(sb) = mc.child("SceneBreaks") {
            d.more_continues.scene_bottom = sb.attr("SceneBottomOfPage") == Some("Yes");
            if let Some(s) = sb.attr("SceneBottom") {
                d.more_continues.scene_bottom_text = s.into();
            }
            d.more_continues.scene_top = sb.attr("SceneTopOfNext") == Some("Yes");
            if let Some(s) = sb.attr("SceneTop") {
                d.more_continues.scene_top_text = s.into();
            }
            d.more_continues.scene_number = sb.attr("ContinuedNumber") == Some("Yes");
        }
    }
}

fn write_header_and_footer(d: &Document, root: &mut Node) {
    let mut hf = root
        .child("HeaderAndFooter")
        .cloned()
        .unwrap_or_else(|| Node::new("HeaderAndFooter"));
    hf.set(
        "HeaderVisible",
        if d.header_footer.show_header {
            "Yes"
        } else {
            "No"
        },
    );
    hf.set(
        "HeaderFirstPage",
        if d.header_footer.header_first_page {
            "Yes"
        } else {
            "No"
        },
    );
    hf.set(
        "FooterVisible",
        if d.header_footer.show_footer {
            "Yes"
        } else {
            "No"
        },
    );
    hf.set(
        "FooterFirstPage",
        if d.header_footer.footer_first_page {
            "Yes"
        } else {
            "No"
        },
    );
    hf.set("StartingPage", d.header_footer.starting_page.to_string());

    for (name, template) in [
        ("Header", &d.header_footer.header),
        ("Footer", &d.header_footer.footer),
    ] {
        let generated = build_header_or_footer_container(name, template);
        let Some(source) = hf.child(name) else {
            hf.put(generated);
            continue;
        };
        let native = parse_header_or_footer_container(source);
        if native == *template || native == parse_header_or_footer_container(&generated) {
            continue;
        }
        let updated = if root.attr("Version") == Some(version13::REVISION) {
            running_text::patch(source, &generated)
        } else {
            generated
        };
        hf.put(updated);
    }

    root.put(hf);
}

fn make_header_text_node(content: String) -> Node {
    let mut t = Node::new("Text");
    t.set("AdornmentStyle", "0");
    t.set("Background", "#FFFFFFFFFFFF");
    t.set("Color", "#000000000000");
    t.set("Font", "Courier Prime");
    t.set("RevisionID", "0");
    t.set("Size", "12");
    t.set("Style", "");
    t.children.push(Child::Text(content));
    t
}

fn build_header_or_footer_container(name: &str, template: &str) -> Node {
    let mut container = Node::new(name);
    let parts: Vec<&str> = template.split('\t').collect();
    let (left, center, right_owned) = match parts.as_slice() {
        [single] => {
            if single.contains("{{Page") {
                ("", "", single.to_string())
            } else if single.contains("{{Collated") || single.contains("{{Active") {
                ("", *single, String::new())
            } else {
                (*single, "", String::new())
            }
        }
        [first, second] => {
            if second.contains("{{Page") {
                if first.contains("{{Collated") || first.contains("{{Active") {
                    ("", *first, second.to_string())
                } else {
                    (*first, "", second.to_string())
                }
            } else {
                (*first, *second, String::new())
            }
        }
        [l, c, r] => (*l, *c, r.to_string()),
        [first, rest @ ..] => {
            let last = rest.last().copied().unwrap_or("");
            if first.contains("{{Collated") || first.contains("{{Active") {
                ("", *first, last.to_string())
            } else {
                (*first, "", last.to_string())
            }
        }
        [] => ("", "", String::new()),
    };
    let right = right_owned.as_str();

    let mut paragraph = Node::new("Paragraph");
    paragraph.set("FirstIndent", "0.00");
    paragraph.set("Leading", "Regular");
    paragraph.set("LeftIndent", "1.25");
    paragraph.set("SpaceBefore", "0");
    paragraph.set("Spacing", "1");
    paragraph.set("StartsNewPage", "No");

    if left.trim().is_empty() && center.trim().is_empty() {
        paragraph.set("Alignment", "Right");
        paragraph.set("RightIndent", "-1.25");
        let right_trimmed = right.trim();
        if right_trimmed.is_empty() {
            paragraph
                .children
                .push(Child::Element(make_header_text_node(" ".into())));
        } else {
            for node in tokenize_header_text(right_trimmed) {
                paragraph.children.push(Child::Element(node));
            }
        }
    } else {
        paragraph.set("Alignment", "Left");
        paragraph.set("RightIndent", "-1.00");
        if !left.trim().is_empty() {
            for node in tokenize_header_text(left.trim()) {
                paragraph.children.push(Child::Element(node));
            }
        }
        if !center.trim().is_empty() || !right.trim().is_empty() {
            paragraph
                .children
                .push(Child::Element(make_header_text_node("\t".into())));
            if !center.trim().is_empty() {
                for node in tokenize_header_text(center.trim()) {
                    paragraph.children.push(Child::Element(node));
                }
            }
        }
        if !right.trim().is_empty() {
            paragraph
                .children
                .push(Child::Element(make_header_text_node("\t".into())));
            for node in tokenize_header_text(right.trim()) {
                paragraph.children.push(Child::Element(node));
            }
        }
        let mut tabstops = Node::new("Tabstops");
        let mut ts1 = Node::new("Tabstop");
        ts1.set("Position", "4.25");
        ts1.set("Type", "Center");
        tabstops.children.push(Child::Element(ts1));
        let mut ts2 = Node::new("Tabstop");
        ts2.set("Position", "7.24");
        ts2.set("Type", "Right");
        tabstops.children.push(Child::Element(ts2));
        paragraph.children.push(Child::Element(tabstops));
    }
    container.children.push(Child::Element(paragraph));
    container
}

fn tokenize_header_text(text: &str) -> Vec<Node> {
    let mut nodes = Vec::new();
    let mut cursor = 0;
    while let Some(start) = text[cursor..].find("{{") {
        let abs_start = cursor + start;
        if abs_start > cursor {
            nodes.push(make_header_text_node(text[cursor..abs_start].into()));
        }
        if let Some(end) = text[abs_start..].find("}}") {
            let token = text[abs_start + 2..abs_start + end].trim();
            let mut dl = Node::new("DynamicLabel");
            dl.set("AdornmentStyle", "0");
            dl.set("Background", "#FFFFFFFFFFFF");
            dl.set("Color", "#000000000000");
            dl.set("Font", "Courier Prime");
            dl.set("RevisionID", "0");
            dl.set("Size", "12");
            dl.set("Style", "");
            let mapped_type = match token {
                "Page" | "Page #" => "Page #",
                "Collated Revisions" => "Collated Revisions",
                "Active Revision" => "Active Revision",
                "Date" | "Last Revised" => "Last Revised",
                "Time" => "Time",
                "Scene" => "Scene",
                "Label" => "Label",
                "File Name" => "File Name",
                "Title" => "Title",
                other => other,
            };
            dl.set("Type", mapped_type);
            nodes.push(dl);
            cursor = abs_start + end + 2;
        } else {
            nodes.push(make_header_text_node(text[abs_start..].into()));
            cursor = text.len();
            break;
        }
    }
    if cursor < text.len() {
        nodes.push(make_header_text_node(text[cursor..].into()));
    }
    nodes
}

fn write_mores_and_continueds(d: &Document, root: &mut Node, revision6: bool) {
    let mut mc = root
        .child("MoresAndContinueds")
        .cloned()
        .unwrap_or_else(|| Node::new("MoresAndContinueds"));
    let mut font = mc
        .child("FontSpec")
        .cloned()
        .unwrap_or_else(|| Node::new("FontSpec"));
    if !d.more_continues.font_family.trim().is_empty() {
        font.set("Font", &d.more_continues.font_family);
    } else if font.attr("Font").is_none() {
        font.set("Font", "Courier Prime");
    }
    if font.attr("Size").is_none() {
        font.set("Size", "12");
    }
    interchange::fill_font_defaults(&mut font, revision6);
    mc.put(font);
    let mut db = mc
        .child("DialogueBreaks")
        .cloned()
        .unwrap_or_else(|| Node::new("DialogueBreaks"));
    db.set(
        "AutomaticCharacterContinueds",
        if d.more_continues.automatic_character_continued {
            "Yes"
        } else {
            "No"
        },
    );
    db.set(
        "BottomOfPage",
        if d.more_continues.dialogue_more {
            "Yes"
        } else {
            "No"
        },
    );
    db.set("DialogueBottom", &d.more_continues.dialogue_more_text);
    db.set("DialogueTop", &d.more_continues.dialogue_continued_text);
    db.set(
        "TopOfNext",
        if d.more_continues.dialogue_continued {
            "Yes"
        } else {
            "No"
        },
    );
    mc.put(db);
    let mut sb = mc
        .child("SceneBreaks")
        .cloned()
        .unwrap_or_else(|| Node::new("SceneBreaks"));
    sb.set(
        "SceneBottomOfPage",
        if d.more_continues.scene_bottom {
            "Yes"
        } else {
            "No"
        },
    );
    sb.set("SceneBottom", &d.more_continues.scene_bottom_text);
    sb.set(
        "SceneTopOfNext",
        if d.more_continues.scene_top {
            "Yes"
        } else {
            "No"
        },
    );
    sb.set("SceneTop", &d.more_continues.scene_top_text);
    sb.set(
        "ContinuedNumber",
        if d.more_continues.scene_number {
            "Yes"
        } else {
            "No"
        },
    );
    mc.put(sb);
    root.put(mc);
}

fn normalize_smart_type_items(items: impl IntoIterator<Item = String>) -> (Vec<String>, usize) {
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    let mut normalized = 0;
    for item in items {
        let value = if item.contains(['\n', '\r']) {
            item.split_whitespace().collect::<Vec<_>>().join(" ")
        } else {
            item.clone()
        };
        if result.len() == SmartTypes::MAX_ITEMS
            || !SmartTypes::valid_item(&value)
            || !seen.insert(value.to_uppercase())
        {
            normalized += 1;
            continue;
        }
        normalized += usize::from(item != value);
        result.push(value);
    }
    (result, normalized)
}

fn write_characters_and_smart_types(d: &Document, root: &mut Node) {
    let character_names: BTreeSet<String> = d
        .paragraphs
        .iter()
        .filter(|p| p.kind == Element::Character)
        .map(|p| scrupulous_studio_doc::character_name(&p.text))
        .filter(|s| !s.is_empty())
        .collect();
    interchange::write_cast(root, &character_names);

    let mut highlighting = root
        .child("CharacterHighlighting")
        .cloned()
        .unwrap_or_else(|| Node::new("CharacterHighlighting"));
    let existing_highlighting: BTreeSet<String> = highlighting
        .elements()
        .filter(|n| n.name == "Character")
        .filter_map(|n| n.attr("Name").map(str::to_uppercase))
        .collect();
    for name in &character_names {
        if !existing_highlighting.contains(name) {
            let mut c = Node::new("Character");
            c.set("Color", "#FFFFFFFFFFFF");
            c.set("Name", name);
            c.set("Visible", "No");
            highlighting.children.push(Child::Element(c));
        }
    }
    root.put(highlighting);

    let mut smart = root
        .child("SmartType")
        .cloned()
        .unwrap_or_else(|| Node::new("SmartType"));
    for category in SmartCategory::ALL {
        let (container, item) = category.xml();
        let mut list = smart
            .child(container)
            .cloned()
            .unwrap_or_else(|| Node::new(container));
        let existing: Vec<_> = list
            .elements()
            .filter(|n| n.name == item)
            .cloned()
            .collect();
        let doc_items = d.smart_types.list(category);
        let fallback;
        let items_to_write = if category == SmartCategory::Characters
            && doc_items.is_empty()
            && d.fdx_source.is_none()
        {
            fallback = normalize_smart_type_items(character_names.iter().cloned()).0;
            &fallback
        } else {
            doc_items
        };
        if !existing
            .iter()
            .map(Node::text)
            .eq(items_to_write.iter().cloned())
        {
            list.children
                .retain(|c| !matches!(c, Child::Element(n) if n.name == item));
            for value in items_to_write {
                let node = existing
                    .iter()
                    .find(|n| n.text() == *value)
                    .cloned()
                    .unwrap_or_else(|| {
                        let mut n = Node::new(item);
                        n.children.push(Child::Text(value.clone()));
                        n
                    });
                list.children.push(Child::Element(node));
            }
        }
        if category == SmartCategory::SceneIntros {
            list.set("Separator", &d.smart_types.intro_separator);
        }
        if category == SmartCategory::Times {
            list.set("Separator", &d.smart_types.time_separator);
        }
        smart.put(list);
    }
    root.put(smart);
}

fn default_header_and_footer() -> Node {
    let mut hf = Node::new("HeaderAndFooter");
    hf.set("FooterFirstPage", "Yes");
    hf.set("FooterVisible", "No");
    hf.set("HeaderFirstPage", "No");
    hf.set("HeaderVisible", "Yes");
    hf.set("StartingPage", "1");
    let mut header = Node::new("Header");
    let mut hp = Node::new("Paragraph");
    hp.set("Alignment", "Right");
    hp.set("FirstIndent", "0.00");
    hp.set("Leading", "Regular");
    hp.set("LeftIndent", "1.25");
    hp.set("RightIndent", "-1.25");
    hp.set("SpaceBefore", "0");
    hp.set("Spacing", "1");
    hp.set("StartsNewPage", "No");
    let mut ht1 = Node::new("Text");
    ht1.set("Font", "Courier Prime");
    ht1.set("Size", "12");
    ht1.children.push(Child::Text("  ".into()));
    hp.children.push(Child::Element(ht1));
    let mut hdl = Node::new("DynamicLabel");
    hdl.set("Font", "Courier Prime");
    hdl.set("Size", "12");
    hdl.set("Type", "Page #");
    hp.children.push(Child::Element(hdl));
    let mut ht2 = Node::new("Text");
    ht2.set("Font", "Courier Prime");
    ht2.set("Size", "12");
    ht2.children.push(Child::Text(".".into()));
    hp.children.push(Child::Element(ht2));
    header.children.push(Child::Element(hp));
    hf.put(header);

    let mut footer = Node::new("Footer");
    let mut fp = Node::new("Paragraph");
    fp.set("Alignment", "Right");
    fp.set("FirstIndent", "0.00");
    fp.set("Leading", "Regular");
    fp.set("LeftIndent", "1.25");
    fp.set("RightIndent", "-1.25");
    fp.set("SpaceBefore", "0");
    fp.set("Spacing", "1");
    fp.set("StartsNewPage", "No");
    let mut ft = Node::new("Text");
    ft.set("Font", "Courier Prime");
    ft.set("Size", "12");
    ft.children.push(Child::Text(" ".into()));
    fp.children.push(Child::Element(ft));
    footer.children.push(Child::Element(fp));
    hf.put(footer);
    hf
}

fn default_root() -> Node {
    let mut root = Node::new("FinalDraft");
    root.set("DocumentType", "Script");
    root.set("Template", "No");
    root.set("Version", "5");
    root.put(Node::new("Content"));

    let mut wm = Node::new("Watermarking");
    wm.set("Opacity", "70");
    wm.set("Position", "Diagonal Descending");
    let mut dc = Node::new("DynamicContent");
    let mut dcp = Node::new("Paragraph");
    dcp.set("Alignment", "Left");
    dcp.set("FirstIndent", "0.00");
    dcp.set("Leading", "Regular");
    dcp.set("LeftIndent", "0.00");
    dcp.set("RightIndent", "1.39");
    dcp.set("SpaceBefore", "0");
    dcp.set("Spacing", "1");
    dcp.set("StartsNewPage", "No");
    dc.children.push(Child::Element(dcp));
    wm.put(dc);
    wm.put(Node::new("Distribution"));
    let mut wmi = Node::new("WatermarkImage");
    wmi.set("Height", "144");
    wm.put(wmi);
    root.put(wm);

    root.put(default_header_and_footer());

    let mut spell = Node::new("SpellCheckIgnoreLists");
    spell.put(Node::new("IgnoredRanges"));
    spell.put(Node::new("IgnoredWords"));
    root.put(spell);

    let mut layout = Node::new("PageLayout");
    layout.set("BackgroundColor", "#FFFFFFFFFFFF");
    layout.set("BottomMargin", "72");
    layout.set("BreakDialogueAndActionAtSentences", "Yes");
    layout.set("DocumentLeading", "Normal");
    layout.set("FooterMargin", "36");
    layout.set("ForegroundColor", "#000000000000");
    layout.set("HeaderMargin", "36");
    layout.set("InvisiblesColor", "#C0C0C0C0C0C0");
    layout.set("TopMargin", "72");
    layout.set("UsesSmartQuotes", "Yes");
    let mut ps = Node::new("PageSize");
    ps.set("Height", "11.00");
    ps.set("Width", "8.50");
    layout.put(ps);
    let mut acl = Node::new("AutoCastList");
    acl.set("AddParentheses", "Yes");
    acl.set("AutomaticallyGenerate", "Yes");
    acl.set("CastListElement", "Cast List");
    layout.put(acl);
    root.put(layout);

    let mut ws = Node::new("WindowState");
    ws.set("Height", "1124");
    ws.set("Left", "0");
    ws.set("Mode", "Normal");
    ws.set("Top", "80");
    ws.set("Width", "870");
    root.put(ws);

    let mut ts = Node::new("TextState");
    ts.set("Scaling", "100");
    ts.set("Selection", "0,0");
    ts.set("ShowInvisibles", "No");
    root.put(ts);

    for (kind, left, right, space_before, align, style, all_caps, next, shortcut, level, size) in [
        (
            "General", "1.50", "7.50", "0", "Left", "", false, "General", "", "1", "12",
        ),
        (
            "Scene Heading",
            "1.50",
            "7.50",
            "24",
            "Left",
            "",
            true,
            "Action",
            "1",
            "2",
            "12",
        ),
        (
            "Action", "1.50", "7.50", "12", "Left", "", false, "Action", "2", "1", "12",
        ),
        (
            "Character",
            "3.50",
            "7.25",
            "12",
            "Left",
            "",
            true,
            "Dialogue",
            "3",
            "1",
            "12",
        ),
        (
            "Parenthetical",
            "3.00",
            "5.50",
            "0",
            "Left",
            "",
            false,
            "Dialogue",
            "4",
            "1",
            "12",
        ),
        (
            "Dialogue", "2.50", "6.00", "0", "Left", "", false, "Action", "5", "1", "12",
        ),
        (
            "Transition",
            "5.50",
            "7.10",
            "12",
            "Right",
            "",
            true,
            "Scene Heading",
            "6",
            "1",
            "12",
        ),
        (
            "Shot", "1.50", "7.50", "12", "Left", "", true, "Action", "7", "1", "12",
        ),
        (
            "Cast List",
            "1.50",
            "7.50",
            "0",
            "Left",
            "",
            true,
            "Action",
            "8",
            "1",
            "12",
        ),
        (
            "New Act",
            "1.50",
            "7.50",
            "12",
            "Center",
            "Bold+Underline",
            true,
            "Scene Heading",
            "9",
            "4",
            "12",
        ),
        (
            "End of Act",
            "1.50",
            "7.50",
            "24",
            "Center",
            "Bold+Underline",
            true,
            "New Act",
            "Ctrl+9",
            "4",
            "12",
        ),
        (
            "Outline Body",
            "1.25",
            "7.50",
            "0",
            "Left",
            "Italic+HiddenText",
            false,
            "Outline Body",
            "Ctrl+0",
            "0",
            "10",
        ),
        (
            "Outline 1",
            "1.25",
            "7.50",
            "10",
            "Left",
            "Italic+HiddenText",
            false,
            "Outline Body",
            "Ctrl+1",
            "4",
            "10",
        ),
        (
            "Outline 2",
            "1.38",
            "7.50",
            "10",
            "Left",
            "Italic+HiddenText",
            false,
            "Outline Body",
            "Ctrl+2",
            "3",
            "10",
        ),
        (
            "Outline 3",
            "1.50",
            "7.50",
            "12",
            "Left",
            "Bold+Italic+HiddenText",
            false,
            "Outline Body",
            "Ctrl+3",
            "2",
            "12",
        ),
        (
            "Outline 4",
            "1.62",
            "7.50",
            "12",
            "Left",
            "Bold+Italic+HiddenText",
            false,
            "Outline Body",
            "Ctrl+4",
            "1",
            "12",
        ),
        (
            "Lyrics", "2.50", "6.00", "0", "Left", "Italic", false, "Lyrics", "", "1", "12",
        ),
    ] {
        let mut settings = Node::new("ElementSettings");
        settings.set("Type", kind);
        let mut f = Node::new("FontSpec");
        f.set("Font", "Courier Prime");
        f.set("Size", size);
        let mut full_style = style.to_string();
        if all_caps {
            if !full_style.is_empty() {
                full_style.push('+');
            }
            full_style.push_str("AllCaps");
        }
        f.set("Style", full_style);
        settings.put(f);
        let mut p = Node::new("ParagraphSpec");
        p.set("LeftIndent", left);
        p.set("RightIndent", right);
        p.set("Alignment", align);
        p.set("SpaceBefore", space_before);
        p.set("Spacing", "1");
        p.set("FirstIndent", "0.00");
        p.set(
            "StartsNewPage",
            if kind == "New Act" { "Yes" } else { "No" },
        );
        settings.put(p);
        let mut b = Node::new("Behavior");
        b.set(
            "PaginateAs",
            if matches!(kind, "New Act" | "Shot") {
                "Scene Heading"
            } else if kind == "End of Act" {
                "Character"
            } else if kind.starts_with("Outline") {
                "General"
            } else {
                kind
            },
        );
        b.set("ReturnKey", next);
        b.set("Shortcut", shortcut);
        b.set("WinShortcut", shortcut);
        settings.put(b);
        let mut o = Node::new("Outline");
        o.set(
            "CanHide",
            if kind.starts_with("Outline") {
                "Yes"
            } else {
                "No"
            },
        );
        o.set("Level", level);
        settings.put(o);
        root.children.push(Child::Element(settings));
    }

    let mut smart = Node::new("SmartType");
    smart.put(Node::new("Characters"));
    let mut ext = Node::new("Extensions");
    for e in ["(V.O.)", "(O.S.)", "(O.C.)", "(CONT'D)", "(SUBTITLE)"] {
        let mut n = Node::new("Extension");
        n.children.push(Child::Text(e.into()));
        ext.children.push(Child::Element(n));
    }
    smart.put(ext);
    let mut si = Node::new("SceneIntros");
    si.set("Separator", ". ");
    for intro in ["Int", "Ext", "I/E"] {
        let mut n = Node::new("SceneIntro");
        n.children.push(Child::Text(intro.into()));
        si.children.push(Child::Element(n));
    }
    smart.put(si);
    smart.put(Node::new("Locations"));
    let mut tod = Node::new("TimesOfDay");
    tod.set("Separator", " - ");
    for t in [
        "Day",
        "Night",
        "Afternoon",
        "Morning",
        "Evening",
        "Later",
        "Moments Later",
        "Continuous",
        "The Next Day",
        "Magic Hour",
        "Dawn",
        "Dusk",
        "Same",
        "Same Time",
    ] {
        let mut n = Node::new("TimeOfDay");
        n.children.push(Child::Text(t.into()));
        tod.children.push(Child::Element(n));
    }
    smart.put(tod);
    let mut tr = Node::new("Transitions");
    for t in [
        "CUT TO:",
        "FADE IN:",
        "FADE OUT.",
        "FADE TO:",
        "DISSOLVE TO:",
        "BACK TO:",
        "MATCH CUT TO:",
        "JUMP CUT TO:",
        "SMASH CUT TO:",
    ] {
        let mut n = Node::new("Transition");
        n.children.push(Child::Text(t.into()));
        tr.children.push(Child::Element(n));
    }
    smart.put(tr);
    root.put(smart);

    let mut mc = Node::new("MoresAndContinueds");
    let mut mcf = Node::new("FontSpec");
    mcf.set("Font", "Courier Prime");
    mcf.set("Size", "12");
    mc.put(mcf);
    let mut db = Node::new("DialogueBreaks");
    db.set("AutomaticCharacterContinueds", "Yes");
    db.set("BottomOfPage", "Yes");
    db.set("DialogueBottom", "(MORE)");
    db.set("DialogueTop", "(CONT'D)");
    db.set("TopOfNext", "Yes");
    mc.put(db);
    let mut sb = Node::new("SceneBreaks");
    sb.set("ContinuedNumber", "No");
    sb.set("SceneBottom", "(CONTINUED)");
    sb.set("SceneBottomOfPage", "No");
    sb.set("SceneTop", "CONTINUED:");
    sb.set("SceneTopOfNext", "No");
    mc.put(sb);
    root.put(mc);

    root.put(Node::new("LockedPages"));

    let mut rev = Node::new("Revisions");
    rev.set("ActiveSet", "1");
    rev.set("Location", "7.75");
    rev.set("RevisionMode", "No");
    rev.set("RevisionsShown", "Active");
    rev.set("ShowPageColor", "No");
    root.put(rev);

    let mut split = Node::new("SplitState");
    split.set("ActivePanel", "1");
    split.set("CardsAcross", "2");
    split.set("ShowAction", "Yes");
    split.set("ShowSceneTitle", "Yes");
    split.set("ShowSummary", "Yes");
    split.set("SplitMode", "None");
    split.set("SplitterPosition", "0");
    let mut sp_panel = Node::new("ScriptPanel");
    sp_panel.set("DisplayMode", "Page");
    let mut sp_font = Node::new("FontSpec");
    sp_font.set("Font", "Arial");
    sp_font.set("Size", "9");
    sp_panel.put(sp_font);
    split.children.push(Child::Element(sp_panel));
    root.put(split);

    let mut macros = Node::new("Macros");
    for (name, elem, text, trans, sc) in [
        ("INT", "Scene Heading", "INT. ", "None", "Ctrl+Alt+1"),
        ("EXT", "Scene Heading", "EXT. ", "None", "Ctrl+Alt+2"),
        ("I/E", "Scene Heading", "I/E ", "None", "Ctrl+Alt+3"),
        ("DAY", "Scene Heading", " - DAY", "Action", "Ctrl+Alt+4"),
        ("NIGHT", "Scene Heading", " - NIGHT", "Action", "Ctrl+Alt+5"),
    ] {
        let mut m = Node::new("Macro");
        m.set("Element", elem);
        m.set("Name", name);
        m.set("Shortcut", sc);
        m.set("Text", text);
        m.set("Transition", trans);
        macros.children.push(Child::Element(m));
    }
    root.put(macros);

    let mut actors = Node::new("Actors");
    for (name, mac_v, pitch, speed) in [
        ("Man 1", "Ralph", "High", "Medium"),
        ("Man 2", "Fred", "Normal", "Medium"),
        ("Woman 1", "Albert", "Normal", "Medium"),
        ("Woman 2", "Kathy", "Normal", "Medium"),
        ("Boy 1", "Junior", "High", "Medium"),
    ] {
        let mut a = Node::new("Actor");
        a.set("MacVoice", mac_v);
        a.set("Name", name);
        a.set("Pitch", pitch);
        a.set("Speed", speed);
        actors.children.push(Child::Element(a));
    }
    root.put(actors);

    let mut cast = Node::new("Cast");
    let mut narr = Node::new("Narrator");
    narr.set("Actor", "");
    cast.children.push(Child::Element(narr));
    root.put(cast);

    let mut sno = Node::new("SceneNumberOptions");
    sno.set("LeftLocation", "0.75");
    sno.set("NumberScheme", "1A");
    sno.set("RightLocation", "7.38");
    sno.set("ShowNumbersOnLeft", "Yes");
    sno.set("ShowNumbersOnRight", "Yes");
    let mut snof = Node::new("FontSpec");
    snof.set("Font", "Courier Prime");
    snof.set("Size", "12");
    sno.put(snof);
    root.put(sno);

    let mut cl = Node::new("CastList");
    cl.set("SortOption", "Alphabetical");
    cl.put(Node::new("CustomOrder"));
    root.put(cl);

    root.put(Node::new("CharacterHighlighting"));

    let mut snp = Node::new("SceneNavigatorPreferences");
    let mut tcs = Node::new("TableColumnSettings");
    tcs.set("IsSortAscending", "Yes");
    tcs.set("SortColumn", "");
    tcs.set("TableIdentifier", "NavDynScenes");
    snp.put(tcs);
    root.put(snp);

    let mut tnp = Node::new("TagsNavigatorPreferences");
    tnp.set("IsSortAscending", "Yes");
    tnp.set("SortColumn", "Order");
    for (width, user_type, label) in [
        ("50", None, "Page"),
        ("64", None, "Scene #"),
        ("50", None, "Intro"),
        ("260", None, "Location"),
        ("90", None, "Time"),
        ("60", None, "Length"),
        ("360", Some("CategoryColumnType"), "Synopsis"),
        ("360", Some("CategoryColumnType"), "Cast Members"),
        ("360", None, "Tags"),
        ("52", None, "Order"),
    ] {
        let mut col = Node::new("Column");
        col.set("Width", width);
        if let Some(ut) = user_type {
            col.set("UserType", ut);
        }
        col.children.push(Child::Text(label.into()));
        tnp.children.push(Child::Element(col));
    }
    root.put(tnp);

    root.put(Node::new("AltCollection"));
    let mut tsl = Node::new("TargetScriptLength");
    tsl.children.push(Child::Text("120".into()));
    root.put(tsl);
    root.put(Node::new("ListItems"));

    let mut db_boards = Node::new("DisplayBoards");
    let mut b1 = Node::new("DisplayBoard");
    b1.set("Height", "10000");
    b1.set("Id", "11e4c6e9-8794-465f-bbdf-64779f3e3e8a");
    b1.set("ScrollOrigin", "0,0");
    b1.set("Type", "Beat");
    b1.set("Width", "24000");
    b1.set("ZoomLevel", "100.000");
    db_boards.children.push(Child::Element(b1));
    let mut b2 = Node::new("DisplayBoard");
    b2.set("Height", "76");
    b2.set("Id", "8c02ac12-0f23-40d7-86c8-9e60ac0933ac");
    b2.set("ScrollOrigin", "0,0");
    b2.set("Type", "StoryMap");
    b2.set("Width", "2000");
    b2.set("ZoomLevel", "100.000");
    db_boards.children.push(Child::Element(b2));
    root.put(db_boards);

    root.put(Node::new("Writers"));
    let mut wm_state = Node::new("WriterMarkup");
    wm_state.set("State", "Off");
    root.put(wm_state);

    let mut td = Node::new("TagData");
    let mut tc = Node::new("TagCategories");
    for (num, name) in [
        ("1", "Synopsis"),
        ("2", "Cast Members"),
        ("3", "Background Actors"),
        ("4", "Stunts"),
        ("5", "Vehicles"),
        ("6", "Props"),
        ("7", "Camera"),
        ("8", "Special Effects"),
        ("9", "Wardrobe"),
        ("10", "Makeup/Hair"),
        ("11", "Animals"),
        ("12", "Animal Wrangler"),
        ("13", "Music"),
        ("14", "Sound"),
        ("15", "Art Department"),
        ("16", "Set Dressing"),
        ("17", "Greenery"),
        ("18", "Security"),
        ("19", "Special Equipment"),
        ("20", "Additional Labor"),
        ("21", "Visual Effects"),
        ("22", "Mechanical Effects"),
        ("23", "Miscellaneous"),
        ("24", "Notes"),
        ("25", "Script Day"),
        ("26", "Unit"),
        ("27", "Sequence"),
        ("28", "Location"),
        ("29", "Comments"),
    ] {
        let mut cat = Node::new("TagCategory");
        cat.set("Number", num);
        cat.set("Name", name);
        cat.set("Style", "Bold");
        cat.set(
            "Color",
            if num == "2" {
                "#00003600B700"
            } else if num == "1" {
                "#000000000000"
            } else {
                "#940011000000"
            },
        );
        tc.children.push(Child::Element(cat));
    }
    td.put(tc);
    root.put(td);

    let mut chars = Node::new("Characters");
    let mut ctcs = Node::new("TableColumnSettings");
    ctcs.set("IsSortAscending", "Yes");
    ctcs.set("SortColumn", "Character");
    ctcs.set("TableIdentifier", "NavDynCharacters");
    for (w, ut, name) in [
        ("150", None, "Character"),
        ("50", Some("TraitColumnType"), "Role"),
        ("63", Some("TraitColumnType"), "Gender"),
        ("70", Some("TraitColumnType"), "Ethnicity"),
        ("83", Some("TraitColumnType"), "Orientation"),
        ("80", Some("TraitColumnType"), "Disability"),
        ("50", Some("TraitColumnType"), "Age"),
        ("85", Some("TraitColumnType"), "Occupation"),
        ("73", None, "Dialogues"),
        ("60", None, "Scenes"),
        ("111", None, "Speaking Scenes"),
        ("138", None, "Non-Speaking Scenes"),
    ] {
        let mut c = Node::new("Column");
        c.set("Width", w);
        if let Some(u) = ut {
            c.set("UserType", u);
        }
        c.children.push(Child::Text(name.into()));
        ctcs.children.push(Child::Element(c));
    }
    chars.put(ctcs);
    let mut ctd = Node::new("CharacterTraitData");
    let mut traits = Node::new("Traits");
    for name in [
        "Age",
        "Disability",
        "Ethnicity",
        "Gender",
        "Occupation",
        "Orientation",
        "Role",
    ] {
        let mut tr = Node::new("Trait");
        tr.set("Name", name);
        tr.set("Type", "text");
        traits.children.push(Child::Element(tr));
    }
    ctd.put(traits);
    ctd.put(Node::new("Holders"));
    chars.put(ctd);
    let mut co = Node::new("ChartOptions");
    co.set("Identifier", "InclusivityAnalysis");
    chars.put(co);
    root.put(chars);

    root.put(Node::new("ScriptNotes"));
    root.put(Node::new("Images"));
    let mut outl = Node::new("Outlines");
    outl.set("Hidden", "No");
    root.put(outl);

    root
}
fn write_title(d: &Document, root: &mut Node, revision6: bool) {
    if root.child("TitlePage").is_none() {
        let before = root
            .children
            .iter()
            .position(|child| matches!(child, Child::Element(node) if node.name == "SmartType"));
        root.children.insert(
            before.unwrap_or(root.children.len()),
            Child::Element(interchange::title_page()),
        );
    }
    let (old, has_text) = title(root);
    if !d.include_title_page {
        if let Some(page) = root.elements_mut().find(|node| node.name == "TitlePage") {
            if let Some(content) = page.elements_mut().find(|node| node.name == "Content") {
                for (index, field) in title_rows(content) {
                    if let Child::Element(row) = &mut content.children[index] {
                        row.set("ScriptCraftField", field.name());
                        patch_text(row, "");
                    }
                }
            } else {
                let mut content = Node::new("Content");
                content.put(interchange::plain_paragraph("1.00", "7.50"));
                page.put(content);
            }
            if has_text {
                reset_title_selection(page);
            }
        }
        return;
    }
    let title = &d.title_page;
    if has_text
        && TitleField::ALL.into_iter().all(|field| {
            old.text(field) == title.text(field) && old.format(field) == title.format(field)
        })
    {
        return;
    }
    let mut title_page = root
        .child("TitlePage")
        .cloned()
        .unwrap_or_else(interchange::title_page);
    let mut content = title_page
        .child("Content")
        .cloned()
        .unwrap_or_else(|| Node::new("Content"));
    let mut rows = title_rows(&content);
    rows.extend(
        content
            .children
            .iter()
            .enumerate()
            .filter_map(|(index, child)| {
                let Child::Element(row) = child else {
                    return None;
                };
                let field = title_field_binding(row)?;
                (row.name == "Paragraph" && text(row).trim().is_empty()).then_some((index, field))
            }),
    );
    rows.sort_unstable_by_key(|&(index, _)| index);
    let mut remaining = BTreeMap::new();
    for &(_, field) in &rows {
        remaining
            .entry(field)
            .or_insert((title.text(field), 0usize))
            .1 += 1;
    }
    for (index, field) in rows {
        let Child::Element(p) = &mut content.children[index] else {
            continue;
        };
        // Store all field bindings before an edit can change how the free-form
        // title page would be classified, for example when the credit is removed.
        p.set("ScriptCraftField", field.name());
        let mut filled_blank = false;
        if old.text(field) != title.text(field)
            && let Some((value, count)) = remaining.get_mut(&field)
        {
            let previous = text(p);
            *count -= 1;
            let boundary = (*count > 0)
                .then(|| {
                    value
                        .match_indices('\n')
                        .nth(previous.split('\n').count() - 1)
                })
                .flatten();
            let (line, rest) =
                boundary.map_or((*value, ""), |(end, _)| (&value[..end], &value[end + 1..]));
            if line != previous {
                let needs_runs = p.child("Text").is_none();
                patch_text(p, line);
                if needs_runs {
                    complete_title_runs(p, revision6);
                }
                filled_blank = previous.trim().is_empty() && !line.trim().is_empty();
            }
            *value = rest;
        }
        if filled_blank || old.format(field) != title.format(field) {
            apply_title_format(p, &title.format(field));
        }
    }
    let mut fields = TitleField::ALL;
    fields.sort_by(|a, b| a.position().total_cmp(&b.position()));
    for field in fields {
        if !title.text(field).is_empty() && !remaining.contains_key(&field) {
            introduce_title_field(&mut content, d, field, revision6);
        }
    }
    if content.children.is_empty() {
        content
            .children
            .push(Child::Element(interchange::plain_paragraph("1.00", "7.50")));
    }
    if TitleField::ALL
        .into_iter()
        .any(|field| old.text(field) != title.text(field))
    {
        reset_title_selection(&mut title_page);
    }
    title_page.put(content);
    root.put(title_page);
}

fn reset_title_selection(page: &mut Node) {
    if let Some(state) = page.elements_mut().find(|node| node.name == "TextState") {
        state.set("Selection", "0,0");
    }
}

fn introduce_title_field(
    content: &mut Node,
    document: &Document,
    field: TitleField,
    revision6: bool,
) {
    let target = ((document.paper.size().1 * field.position() - 72.0) / 12.0).max(0.0) as usize;
    let mut rows = Vec::new();
    let mut first = 0;
    let mut last = content.children.len();
    for (index, child) in content.children.iter().enumerate() {
        if let Child::Element(row) = child
            && row.name == "Paragraph"
        {
            rows.push(index);
            if let Some(existing) = title_field_binding(row) {
                if existing.position() < field.position() {
                    first = index + 1;
                } else {
                    last = last.min(index);
                }
            }
        }
    }
    // Reuse the original blank rows when they are already in the right part of the page.
    // When the existing fields are in a custom order, insert ahead of the next field.
    first = first.min(last);
    if last == content.children.len() {
        for _ in rows.len()..=target {
            rows.push(content.children.len());
            content
                .children
                .push(Child::Element(interchange::plain_paragraph("1.00", "7.50")));
        }
        last = content.children.len();
    }
    let preferred = rows.get(target).copied().unwrap_or(last).clamp(first, last);
    let blank = rows
        .iter()
        .copied()
        .filter(|&index| (first..last).contains(&index))
        .filter(|&index| {
            matches!(&content.children[index], Child::Element(row)
                if title_field_binding(row).is_none()
                    && text(row).trim().is_empty()
                    && row.elements().all(|node| node.name == "Text"))
        })
        .min_by_key(|&index| index.abs_diff(preferred));
    let index = blank.unwrap_or_else(|| {
        content.children.insert(
            preferred,
            Child::Element(interchange::plain_paragraph("1.00", "7.50")),
        );
        preferred
    });
    if let Child::Element(row) = &mut content.children[index] {
        row.set("ScriptCraftField", field.name());
        patch_text(row, document.title_page.text(field));
        complete_title_runs(row, revision6);
        apply_title_format(row, &document.title_page.format(field));
    }
}

fn complete_title_runs(row: &mut Node, revision6: bool) {
    for run in row.elements_mut().filter(|node| node.name == "Text") {
        for (key, value) in [("Font", "Courier Final Draft"), ("Size", "12")] {
            if run.attr(key).is_none() {
                run.set(key, value);
            }
        }
        interchange::fill_font_defaults(run, revision6);
    }
}
fn apply_title_format(p: &mut Node, format: &TitleFormat) {
    p.set(
        "Alignment",
        match format.alignment {
            TitleAlignment::Left => "Left",
            TitleAlignment::Center => "Center",
            TitleAlignment::Right => "Right",
            TitleAlignment::Justify => "Full",
        },
    );
    p.set(
        "ScriptCraftUppercase",
        if format.uppercase { "Yes" } else { "No" },
    );
    let mut style = format.style;
    style.strikethrough |= format.strikethrough;
    for run in p.elements_mut().filter(|n| n.name == "Text") {
        let tags = merge_style_tokens(
            run.attr("Style").unwrap_or(""),
            &style,
            Some(format.uppercase),
        );
        run.set("Style", tags);
        if run.attr("Font").is_none() {
            run.set("Font", "Courier Prime");
        }
    }
}
fn patch_content(
    d: &Document,
    n: &mut Node,
    paragraphs: &[Paragraph],
    index: &mut usize,
    originals: &BTreeMap<Id, (&Node, bool)>,
    old_definitions: &[scrupulous_studio_doc::ElementDefinition],
) {
    for child in n.elements_mut() {
        if child.name == "DualDialogue" {
            patch_content(d, child, paragraphs, index, originals, old_definitions);
        } else if child.name == "Paragraph" {
            if child.child("DualDialogue").is_some() {
                for group in child.elements_mut().filter(|n| n.name == "DualDialogue") {
                    patch_content(d, group, paragraphs, index, originals, old_definitions);
                }
            } else if let Some(p) = paragraphs.get(*index) {
                *child = patch_para(d, p, originals.get(&p.id).copied(), old_definitions);
                *index += 1;
            }
        }
    }
}
#[derive(Default)]
struct ContentPassthrough<'a> {
    leading: Vec<Child>,
    after: BTreeMap<Id, Vec<Child>>,
    dual_groups: BTreeMap<(Id, Id), (&'a Node, &'a [Id])>,
}

fn source_content_extras<'a>(
    content: &'a Node,
    source_ids: &'a [Id],
    paragraphs: &[Paragraph],
) -> Result<ContentPassthrough<'a>> {
    let live: BTreeSet<Id> = paragraphs.iter().map(|paragraph| paragraph.id).collect();
    let mut passthrough = ContentPassthrough::default();
    let mut cursor = 0usize;
    let mut anchor = None;

    for child in &content.children {
        let script = match child {
            Child::Element(node) if matches!(node.name.as_str(), "Paragraph" | "DualDialogue") => {
                Some(node)
            }
            _ => None,
        };
        let mut nested = Vec::new();
        let count = script.map_or(0, |node| {
            if node.name == "DualDialogue" {
                script_nodes(node, &mut nested, true);
            } else if node.child("DualDialogue").is_some() {
                script_nodes(node, &mut nested, false);
            } else {
                return 1;
            }
            nested.len()
        });
        if count == 0 {
            if let Some(id) = anchor {
                passthrough.after.entry(id).or_default().push(child.clone());
            } else {
                passthrough.leading.push(child.clone());
            }
            continue;
        }
        let end = cursor + count;
        let ids = source_ids
            .get(cursor..end)
            .ok_or_else(|| invalid("FDX paragraph bindings disagree"))?;
        if let Some(node) = script {
            let mut cues = nested.iter().zip(ids).filter_map(|((paragraph, _), &id)| {
                (kind(paragraph) == Element::Character).then_some(id)
            });
            if let (Some(left), Some(right), None) = (cues.next(), cues.next(), cues.next()) {
                passthrough.dual_groups.insert((left, right), (node, ids));
            }
        }
        cursor = end;
        anchor = ids
            .iter()
            .rev()
            .find(|id| live.contains(id))
            .copied()
            .or(anchor);
    }
    if cursor != source_ids.len() {
        return Err(invalid("FDX paragraph bindings disagree"));
    }

    Ok(passthrough)
}

fn write_dual_dialogue(
    old: Option<(&Node, &[Id])>,
    paragraphs: &[Paragraph],
    mut write: impl FnMut(&Paragraph) -> Node,
) -> Result<Node> {
    fn populate(
        group: &mut Node,
        old_ids: &[Id],
        paragraphs: &[Paragraph],
        write: &mut impl FnMut(&Paragraph) -> Node,
    ) -> Result<()> {
        let ContentPassthrough {
            leading, mut after, ..
        } = source_content_extras(group, old_ids, paragraphs)?;
        group.children = leading;
        for paragraph in paragraphs {
            group.children.push(Child::Element(write(paragraph)));
            append_content_extras(&mut group.children, &mut after, &[paragraph.id]);
        }
        Ok(())
    }

    if let Some((source, ids)) = old {
        let mut wrapper = source.clone();
        if wrapper.name == "DualDialogue" {
            populate(&mut wrapper, ids, paragraphs, &mut write)?;
        } else if let Some(group) = wrapper
            .elements_mut()
            .find(|node| node.name == "DualDialogue")
        {
            populate(group, ids, paragraphs, &mut write)?;
        }
        Ok(wrapper)
    } else {
        let mut group = Node::new("DualDialogue");
        populate(&mut group, &[], paragraphs, &mut write)?;
        let mut wrapper = Node::new("Paragraph");
        wrapper.set("Type", "General");
        wrapper.put(group);
        Ok(wrapper)
    }
}

fn append_content_extras(
    output: &mut Vec<Child>,
    extras: &mut BTreeMap<Id, Vec<Child>>,
    paragraph_ids: &[Id],
) {
    for id in paragraph_ids {
        if let Some(children) = extras.remove(id) {
            output.extend(children);
        }
    }
}

fn patch_element_settings(
    source: Option<&Node>,
    def: &scrupulous_studio_doc::ElementDefinition,
    baseline: Option<&scrupulous_studio_doc::ElementDefinition>,
    revision6: bool,
    retain_template_outline: bool,
) -> Node {
    let mut node = source
        .cloned()
        .unwrap_or_else(|| Node::new("ElementSettings"));
    node.set("Type", &def.name);
    let font_baseline = baseline.filter(|_| node.child("FontSpec").is_some());
    let mut font = node
        .child("FontSpec")
        .cloned()
        .unwrap_or_else(|| Node::new("FontSpec"));
    if font.attr("Font").is_none() {
        font.set("Font", "Courier Prime");
    }
    if font_baseline.is_none_or(|old| old.font_size != def.font_size) {
        font.set("Size", def.font_size.to_string());
    }
    if font_baseline.is_none_or(|old| old.style != def.style || old.uppercase != def.uppercase) {
        let styles = merge_style_tokens(
            font.attr("Style").unwrap_or(""),
            &def.style,
            Some(def.uppercase),
        );
        font.set("Style", styles);
    }
    node.put(font);
    let spec_baseline = baseline.filter(|_| node.child("ParagraphSpec").is_some());
    let mut p = node
        .child("ParagraphSpec")
        .cloned()
        .unwrap_or_else(|| Node::new("ParagraphSpec"));
    if spec_baseline.is_none_or(|old| old.alignment != def.alignment) {
        p.set(
            "Alignment",
            match def.alignment {
                TitleAlignment::Left => "Left",
                TitleAlignment::Center => "Center",
                TitleAlignment::Right => "Right",
                TitleAlignment::Justify => "Full",
            },
        );
    }
    for (name, value, previous) in [
        ("Spacing", def.spacing, spec_baseline.map(|old| old.spacing)),
        (
            "SpaceBefore",
            def.space_before * def.font_size,
            spec_baseline.map(|old| old.space_before * old.font_size),
        ),
        ("LeftIndent", def.left, spec_baseline.map(|old| old.left)),
        ("RightIndent", def.right, spec_baseline.map(|old| old.right)),
        (
            "FirstIndent",
            def.first_line_indent,
            spec_baseline.map(|old| old.first_line_indent),
        ),
    ] {
        if previous != Some(value) {
            p.set(name, value.to_string());
        }
    }
    if spec_baseline.is_none_or(|old| old.start_new_page != def.start_new_page) {
        p.set(
            "StartsNewPage",
            if def.start_new_page { "Yes" } else { "No" },
        );
    }
    node.put(p);
    let behavior_baseline = baseline.filter(|_| node.child("Behavior").is_some());
    let mut b = node
        .child("Behavior")
        .cloned()
        .unwrap_or_else(|| Node::new("Behavior"));
    if behavior_baseline.is_none_or(|old| old.paginate_as != def.paginate_as) {
        b.set(
            "PaginateAs",
            scrupulous_studio_doc::default_element_name(def.paginate_as),
        );
    }
    if behavior_baseline.is_none_or(|old| old.next_element != def.next_element) {
        b.set("ReturnKey", &def.next_element);
    }
    if behavior_baseline.is_none_or(|old| old.shortcut != def.shortcut)
        && (def.shortcut.is_some()
            || b.attr("Shortcut")
                .is_none_or(|s| s.is_empty() || s.parse::<u8>().is_ok()))
    {
        let synchronize_windows =
            b.attr("WinShortcut").is_none() || b.attr("WinShortcut") == b.attr("Shortcut");
        let shortcut = def.shortcut.map_or(String::new(), |n| n.to_string());
        if synchronize_windows {
            b.set("WinShortcut", &shortcut);
        }
        b.set("Shortcut", shortcut);
    }
    node.put(b);
    if !(retain_template_outline && def.outline.is_none())
        && (revision6 || baseline.is_some() || def.outline.is_some())
    {
        version13::write_element_outline(
            &mut node,
            def.outline,
            baseline.and_then(|old| old.outline),
        );
    }
    node
}

fn write_xml(
    d: &Document,
    target_version: Option<FdxTargetVersion>,
    native_only: bool,
    recalculate_scenes: bool,
) -> Result<FdxWriteResult> {
    d.validate()?;
    let projected = crate::project_export_emphasis(d);
    let d = projected.as_ref();
    // Start from retained XML when available so vendor fields that the document model does
    // not understand can survive a round trip; new documents get a minimal FDX skeleton.
    let mut root = if let Some(source) = &d.fdx_source {
        xml::parse(&source.xml)?
    } else {
        default_root()
    };
    let retained_revision6 = version13::metadata::take(&mut root);
    let retained_presentation = presentation::take(&mut root);
    let source_revision6 = root.attr("Version") == Some(version13::REVISION);
    let source_revision5 = root.attr("Version") == Some("5");
    let source_revision = if source_revision6 { 6 } else { 5 };
    let target_revision = target_version.map_or(source_revision, |target| {
        if target.xml_version() == version13::REVISION {
            6
        } else {
            5
        }
    });
    let revision_crossing = (source_revision5 || source_revision6)
        && d.fdx_source.is_some()
        && source_revision != target_revision;
    let returning_presentation = retained_presentation
        .as_ref()
        .filter(|_| revision_crossing)
        .and_then(presentation::Presentation::read)
        .filter(|saved| saved.returns_to(target_revision));
    let returning_layout_matches = returning_presentation
        .as_ref()
        .is_some_and(|saved| saved.scene_layout_matches(&root));
    let old_definitions = element_settings(&root);
    if let Some(target_version) = target_version {
        root.set("Version", target_version.xml_version());
    } else if native_only && !source_revision6 {
        root.set("Version", FdxTargetVersion::FinalDraft12.xml_version());
    }
    let revision6 = root.attr("Version") == Some(version13::REVISION);
    let mut original = Vec::new();
    script_nodes(
        root.child("Content")
            .ok_or_else(|| invalid("missing Content"))?,
        &mut original,
        false,
    );
    if d.fdx_source
        .as_ref()
        .is_some_and(|s| s.paragraph_ids.len() != original.len())
    {
        return Err(invalid("FDX source and paragraph bindings disagree"));
    }
    let originals: BTreeMap<_, _> = d
        .fdx_source
        .as_ref()
        .map(|s| {
            s.paragraph_ids
                .iter()
                .copied()
                .zip(original.iter().copied())
                .collect()
        })
        .unwrap_or_default();
    let legacy = original
        .iter()
        .any(|(node, _)| node.attr("ScriptCraftId").is_some());
    let native_document = (native_only
        && !source_revision6
        && retained_revision6.is_none()
        && (!source_revision5 || legacy))
        .then(|| native::normalize_automatic_continueds(d, &root, &originals))
        .flatten();
    let d = native_document.as_ref().unwrap_or(d);
    let old_paragraphs: Vec<_> = d
        .fdx_source
        .iter()
        .flat_map(|source| {
            source
                .paragraph_ids
                .iter()
                .zip(&original)
                .map(|(&id, &(node, dual))| paragraph(node, id, dual))
        })
        .collect();
    let mut content = root
        .child("Content")
        .cloned()
        .unwrap_or_else(|| Node::new("Content"));
    let same_structure = d.fdx_source.as_ref().is_some_and(|s| {
        s.paragraph_ids
            .iter()
            .copied()
            .eq(d.paragraphs.iter().map(|p| p.id))
            && d.paragraphs
                .iter()
                .zip(&original)
                .all(|(p, (_, dual))| p.dual == *dual)
    });
    // Stable paragraph IDs and unchanged dual-dialogue membership allow in-place patching.
    // For structural edits, rebuild the order and reattach retained XML to surviving anchors.
    if same_structure {
        patch_content(
            d,
            &mut content,
            &d.paragraphs,
            &mut 0,
            &originals,
            &old_definitions,
        );
    } else {
        let mut passthrough = if let Some(source) = &d.fdx_source {
            source_content_extras(
                root.child("Content")
                    .ok_or_else(|| invalid("missing Content"))?,
                &source.paragraph_ids,
                &d.paragraphs,
            )?
        } else {
            ContentPassthrough::default()
        };
        content.children = std::mem::take(&mut passthrough.leading);
        let mut i = 0;
        while let Some(p) = d.paragraphs.get(i) {
            let mut next = i + 1;
            if p.kind == Element::Character {
                while d
                    .paragraphs
                    .get(next)
                    .is_some_and(|p| matches!(p.kind, Element::Dialogue | Element::Parenthetical))
                {
                    next += 1;
                }
                if d.paragraphs
                    .get(next)
                    .is_some_and(|p| p.kind == Element::Character && p.dual)
                {
                    let mut end = next + 1;
                    while d.paragraphs.get(end).is_some_and(|p| {
                        matches!(p.kind, Element::Dialogue | Element::Parenthetical)
                    }) {
                        end += 1;
                    }
                    let group = write_dual_dialogue(
                        passthrough
                            .dual_groups
                            .remove(&(p.id, d.paragraphs[next].id)),
                        &d.paragraphs[i..end],
                        |p| patch_para(d, p, originals.get(&p.id).copied(), &old_definitions),
                    )?;
                    content.children.push(Child::Element(group));
                    let ids: Vec<Id> = d.paragraphs[i..end]
                        .iter()
                        .map(|paragraph| paragraph.id)
                        .collect();
                    append_content_extras(&mut content.children, &mut passthrough.after, &ids);
                    i = end;
                    continue;
                }
            }
            content.children.push(Child::Element(patch_para(
                d,
                p,
                originals.get(&p.id).copied(),
                &old_definitions,
            )));
            append_content_extras(&mut content.children, &mut passthrough.after, &[p.id]);
            i += 1;
        }
    }
    let mut patched = Vec::new();
    script_nodes(&content, &mut patched, false);
    let mut original_settings = Document::default();
    read_mores_and_continueds(&root, &mut original_settings);
    let element_layout_changed =
        version13::element_layout_changed(&d.element_definitions, &old_definitions);
    let layout_changed = recalculate_scenes
        || !same_structure
        || (legacy && interchange::has_legacy_scene_measurements(&root))
        || d.paper != paper(&root)
        || d.show_scene_numbers != numbers(&root)
        || d.more_continues != original_settings.more_continues
        || element_layout_changed
        || d.paragraphs
            .iter()
            .zip(&old_paragraphs)
            .any(|(after, before)| {
                after.omitted != before.omitted || after.scene_number != before.scene_number
            })
        || patched
            .iter()
            .zip(&original)
            .any(|((after, _), (before, _))| {
                const LAYOUT_ATTRS: &[&str] = &[
                    "Type",
                    "FirstIndent",
                    "LeftIndent",
                    "RightIndent",
                    "SpaceBefore",
                    "Spacing",
                    "StartsNewPage",
                    "Alignment",
                    "Leading",
                ];
                text(after) != text(before)
                    || LAYOUT_ATTRS
                        .iter()
                        .any(|name| after.attr(name) != before.attr(name))
                    || (legacy
                        && before.child("SceneProperties").is_some_and(|scene| {
                            scene.attr("Length") == Some("1/8")
                                && scene.attr("Page") == Some("1")
                                && scene.attr("Title").is_none()
                        }))
            });
    let locked_pages_unchanged = production::locked_pages_match(
        d,
        &root,
        &positions::locations(Some(&content), &d.paragraphs),
    );
    let layout_changed = layout_changed
        || !locked_pages_unchanged
        || (revision_crossing
            && patched
                .iter()
                .zip(&original)
                .any(|((after, _), (before, _))| {
                    !presentation::matching_run_layout(before, after)
                }));
    let source_presentation = (revision_crossing && !native_only).then(|| {
        presentation::SourcePresentation::capture(
            source_revision,
            &originals,
            &content,
            !layout_changed,
        )
    });
    let notes::WrittenNotes {
        table,
        unanchored: unmapped_notes,
        private_count: private_notes,
        native_ids: note_ids,
    } = notes::write(d, &root, &old_paragraphs, &original, &content);
    let preserved_scene_arcs = originals
        .iter()
        .filter_map(|(&id, (node, _))| {
            node.child("SceneProperties")?.child("SceneArcBeats")?;
            Some(id)
        })
        .collect();
    if let Some(table) = table {
        root.put(table);
    }
    notes::write_unanchored(&mut root, unmapped_notes);
    let private_tags = tags::write(d, &mut root, &mut content);
    let restored_runs = returning_presentation
        .as_ref()
        .filter(|_| !element_layout_changed)
        .map(|saved| saved.matching_runs(&root, &content))
        .unwrap_or_default();
    let restore_scene_pages = returning_layout_matches && !layout_changed;
    if restore_scene_pages && let Some(saved) = &returning_presentation {
        saved.restore_scenes(&mut content);
    }
    let original_locations = positions::locations(root.child("Content"), &old_paragraphs);
    let locations = positions::locations(Some(&content), &d.paragraphs);
    editor_state::write(&mut root, d, &original_locations, &locations);
    let refresh_scene_pages =
        layout_changed || (source_revision6 != revision6 && !restore_scene_pages);
    interchange::write_dual_dialogue_defaults(&mut content, revision6, source_revision6);
    interchange::write_scenes(
        d,
        &root,
        &mut content,
        refresh_scene_pages,
        &old_paragraphs,
        &preserved_scene_arcs,
    );
    production::collapse_omissions(d, &mut content);
    root.put(content);
    root.children.retain(|c| !matches!(c, Child::Element(n) if n.name == "ElementSettings" && n.attr("Type").is_some_and(|name| !d.element_definitions.iter().any(|def| def.name == name))));
    for def in &d.element_definitions {
        let source = root
            .elements()
            .find(|n| n.name == "ElementSettings" && n.attr("Type") == Some(def.name.as_str()));
        let old_def = old_definitions.iter().find(|old| old.name == def.name);
        if d.fdx_source.is_some() && source.is_some() && old_def == Some(def) {
            continue;
        }
        if source_revision6
            && source.is_none()
            && old_def == Some(def)
            && !d.paragraphs.iter().any(|p| {
                p.definition
                    .as_deref()
                    .unwrap_or_else(|| scrupulous_studio_doc::default_element_name(p.kind))
                    == def.name
            })
        {
            continue;
        }
        let baseline = old_def.filter(|_| source.is_some());
        let node = patch_element_settings(source, def, baseline, revision6, d.fdx_source.is_none());
        if let Some(existing) = root
            .elements_mut()
            .find(|n| n.name == "ElementSettings" && n.attr("Type") == Some(def.name.as_str()))
        {
            *existing = node;
        } else {
            root.children.push(Child::Element(node));
        }
    }
    write_characters_and_smart_types(d, &mut root);
    write_title(d, &mut root, revision6);
    let synthesize_revision_header =
        d.fdx_source.is_none() || root.child("HeaderAndFooter").is_none();
    write_header_and_footer(d, &mut root);
    write_mores_and_continueds(d, &mut root, revision6);
    spelling::write(&mut root, d);
    let mut layout = root
        .child("PageLayout")
        .cloned()
        .unwrap_or_else(|| Node::new("PageLayout"));
    layout.set(
        "UsesSmartQuotes",
        if d.writer_preferences.smart_quotes {
            "Yes"
        } else {
            "No"
        },
    );
    if paper(&root) != d.paper || d.fdx_source.is_none() {
        let mut size = layout
            .child("PageSize")
            .cloned()
            .unwrap_or_else(|| Node::new("PageSize"));
        let (w, h) = d.paper.size();
        size.set("Width", format!("{:.4}", w / 72.0));
        size.set("Height", format!("{:.4}", h / 72.0));
        layout.put(size);
    }
    root.put(layout);
    if native_only && root.child("Revisions").is_none() {
        root.put(Node::new("Revisions"));
    }
    production::write(
        d,
        &mut root,
        &original_locations,
        &locations,
        synthesize_revision_header,
    );
    interchange::complete_native_settings(&mut root, revision6);
    if matches!(root.attr("Version"), Some("5" | version13::REVISION)) {
        interchange::write_page_goal(&mut root, d.page_goal);
    }
    if revision6 != source_revision6 {
        interchange::translate_typography(&mut root, revision6);
    }
    let paragraph_uuids = if revision6 {
        version13::finish_export(
            &mut root,
            d,
            source_revision6,
            !native_only,
            &old_definitions,
            retained_revision6.as_ref().filter(|_| !source_revision6),
        )
    } else {
        // Scrupulous targets also assign ScriptCraftId to revision 6 paragraphs.
        // Those IDs are not evidence that the source used the old Courier defaults.
        if !source_revision6 && (legacy || !source_revision5) {
            font(&mut root, false);
        }
        if legacy || source_revision6 {
            version12::compact_body_runs(&mut root, source_revision6);
        }
        BTreeMap::new()
    };
    if let Some(saved) = &returning_presentation {
        saved.restore_runs(&mut root, &restored_runs);
    }
    if native_only {
        native::finish_export(&mut root);
    } else {
        let note_ids = if revision6 { note_ids } else { BTreeMap::new() };
        root.put(interchange::private_data(d, paragraph_uuids, note_ids)?);
    }
    let target_revision5 = target_version.is_some() && root.attr("Version") == Some("5");
    let omits_revision6 = native_only
        && !revision6
        && (retained_revision6.is_some() || source_revision6 && target_revision5);
    let preserve_revision6 = if !native_only && !revision6 {
        if source_revision6 && target_revision5 {
            Some(version13::metadata::capture(&mut root))
        } else {
            retained_revision6
        }
    } else {
        None
    };
    let dropped_v13_outline_metadata = if target_revision5 {
        version12::finish_export(&mut root, source_revision6)
    } else {
        0
    };
    let saved_revision6_metadata = preserve_revision6.is_some();
    if let Some(saved) = preserve_revision6 {
        root.put(saved);
    }
    let mut presentation_omitted = false;
    let presentation = if let Some(source) = source_presentation {
        match source.encode(&root) {
            Ok(saved) => saved,
            Err(_) => {
                presentation_omitted = true;
                None
            }
        }
    } else if !native_only && !revision_crossing {
        retained_presentation
    } else {
        None
    };
    let has_presentation = presentation.is_some();
    if let Some(presentation) = presentation {
        root.put(presentation);
    }
    root.validate_xml_characters()?;
    let serialize = |root: &Node| {
        let mut out = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\" ?>\n".to_string();
        root.serialize_indented(&mut out);
        out.push('\n');
        out
    };
    let mut out = serialize(&root);
    if has_presentation && out.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
        presentation::take(&mut root);
        presentation_omitted = true;
        out = serialize(&root);
    }
    if out.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
        return Err(invalid("serialized file exceeds 16 MiB"));
    }
    let mut issues = export_issues(d, private_tags, private_notes, native_only);
    if presentation_omitted {
        issues.push(issue(
            "fdx_revision_presentation_exceeds_limit",
            "portable_limit",
            "The original revision's run formatting and scene measurements could not fit in the FDX metadata.",
            1,
            None,
        ));
    }
    if omits_revision6 {
        issues.push(issue(
            "fdx13_metadata_omitted_from_native_fdx12",
            "portable_limit",
            "Native revision 5 exports omit Final Draft 13 document and paragraph IDs and revision 6-only view settings.",
            1,
            None,
        ));
    }
    if dropped_v13_outline_metadata > 0 {
        let detail = if saved_revision6_metadata {
            "Scrupulous retained the supported outline settings in its private extension for a later Final Draft 13 export."
        } else {
            "Those outline view settings were omitted."
        };
        issues.push(issue(
            "fdx13_outline_metadata_omitted_from_fdx12",
            "portable_limit",
            format!("FDX revision 5 cannot store {dropped_v13_outline_metadata} Final Draft 13 paragraph outline-level or Story Map lane entries in native XML. {detail}"),
            dropped_v13_outline_metadata,
            None,
        ));
    }
    Ok(FdxWriteResult { xml: out, issues })
}

fn export_issues(
    d: &Document,
    private_tags: usize,
    private_notes: usize,
    native_only: bool,
) -> Vec<FdxIssue> {
    let mut private_fields = Vec::new();
    if !d.schedule.is_empty() {
        private_fields.push("schedule entries");
    }
    if !d.beats.is_empty() {
        private_fields.push("beats");
    }
    if !d.scene_mappings.is_empty() {
        private_fields.push("scene mappings");
    }
    if d.story_embryo.is_some() {
        private_fields.push("Story Embryo plot points");
    }
    if !d.versions.is_empty() {
        private_fields.push("named versions");
    }
    if !d.character_genders.is_empty() {
        private_fields.push("character gender assignments");
    }
    if !d.script_dictionary.is_empty() {
        private_fields.push("script dictionary entries");
    }
    if d.storyboard.is_some() {
        private_fields.push("storyboard data");
    }
    if d.pitch_deck.is_some() {
        private_fields.push("pitch deck data");
    }
    if d.notes.iter().any(|note| note.resolved) {
        private_fields.push("resolved note state");
    }
    if d.paragraphs
        .iter()
        .any(|paragraph| paragraph.subtitle_timing.is_some())
    {
        private_fields.push("subtitle timing");
    }

    let mut issues = Vec::new();
    if private_notes > 0 {
        let handling = if native_only {
            "The native export omits these notes."
        } else {
            "These notes were saved in Scrupulous's private FDX extension."
        };
        issues.push(issue(
            "fdx_notes_without_text_anchor",
            "portable_limit",
            format!("{private_notes} ScriptNote(s) have no document-level anchor, such as notes inside an omitted scene or on an individual dual-dialogue line. {handling}"),
            private_notes,
            None,
        ));
    }
    if private_tags > 0 {
        let handling = if native_only {
            "The native export omits these tags."
        } else {
            "These tags were saved in Scrupulous's private FDX extension."
        };
        issues.push(issue(
            "fdx_tags_without_text_anchor",
            "portable_limit",
            format!("{private_tags} production tag(s) could not be attached to a unique, non-overlapping phrase on their paragraph. {handling}"),
            private_tags,
            None,
        ));
    }
    if !private_fields.is_empty() {
        let handling = if native_only {
            "are omitted from the native FDX export."
        } else {
            "are stored in Scrupulous's private FDX extension and may be removed by other FDX editors."
        };
        issues.push(issue(
            "scriptcraft_private_data",
            "portable_limit",
            format!("{} {handling}", private_fields.join(", ")),
            private_fields.len(),
            None,
        ));
    }
    if d.title_page.image.is_some() {
        issues.push(issue(
            "title_image_private",
            "portable_limit",
            if native_only {
                "The native FDX export omits the Scrupulous title-page image."
            } else {
                "The title-page image is stored in Scrupulous's private FDX extension and may be removed by other FDX editors."
            },
            1,
            None,
        ));
    }
    issues
}

/// Writes FDX and reports Scrupulous-only data that may not survive in other editors.
pub fn write_with_report(d: &Document) -> Result<FdxWriteResult> {
    write_xml(d, None, false, false)
}

/// Writes an FDX file targeted at a numbered Final Draft application release.
pub fn write_with_report_for_version(
    d: &Document,
    target_version: FdxTargetVersion,
) -> Result<FdxWriteResult> {
    write_xml(d, Some(target_version), false, false)
}

/// Writes native XML, retaining revision 6 for Final Draft 13 sources.
pub fn write_native_with_report(d: &Document) -> Result<FdxWriteResult> {
    write_xml(d, None, true, false)
}

/// Writes native XML for a specific release, without Scrupulous extensions.
pub fn write_native_with_report_for_version(
    d: &Document,
    target_version: FdxTargetVersion,
) -> Result<FdxWriteResult> {
    write_xml(d, Some(target_version), true, false)
}

/// Writes the selected FDX export format, optionally refreshing scene navigator measurements.
pub fn write_format_with_report(
    d: &Document,
    format: crate::ExportFormat,
    recalculate_scenes: bool,
) -> Result<FdxWriteResult> {
    use crate::ExportFormat::*;
    let version = match format {
        FinalDraft | FinalDraftNative => None,
        FinalDraft11 => Some(FdxTargetVersion::FinalDraft11),
        FinalDraft12 | FinalDraft12Native => Some(FdxTargetVersion::FinalDraft12),
        FinalDraft13 | FinalDraft13Native => Some(FdxTargetVersion::FinalDraft13),
        _ => return Err(invalid("selected format is not an FDX export")),
    };
    write_xml(d, version, format.is_native_fdx(), recalculate_scenes)
}

/// Writes FDX, discarding export diagnostics for compatibility.
pub fn write(d: &Document) -> Result<String> {
    write_with_report(d).map(|result| result.xml)
}

/// Writes FDX for a specific Final Draft release, discarding export diagnostics.
pub fn write_for_version(d: &Document, target_version: FdxTargetVersion) -> Result<String> {
    write_with_report_for_version(d, target_version).map(|result| result.xml)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
