use super::{Node, attr, base_style, flag, number, put_attr, put_num, write_emphasis};
use scrupulous_studio_doc::{
    Document, Element, ElementDefinition, Paragraph, ParagraphFormatOverride, TextStyle,
    TitleAlignment, default_element_name, standard_elements,
};

const UNITS_PER_INCH: f32 = 254.0;
const LEFT_MARGIN: f32 = 381.0;
const RIGHT_MARGIN: f32 = 254.0;

pub(super) struct Geometry {
    left: f32,
    right: f32,
}

impl Geometry {
    pub(super) fn read(root: &Node) -> Self {
        let settings = root.child("settings");
        let width = number(settings, "page_width")
            .filter(|v| *v > 0.0)
            .map_or(2159.0, |v| if v > 100.0 { v } else { v * UNITS_PER_INCH });
        Self {
            left: number(settings, "margin_left").unwrap_or(LEFT_MARGIN),
            right: width - number(settings, "margin_right").unwrap_or(RIGHT_MARGIN),
        }
    }

    pub(super) fn for_export(page_width: i32) -> Self {
        Self {
            left: LEFT_MARGIN,
            right: page_width as f32 - RIGHT_MARGIN,
        }
    }

    fn left(&self, indent: f32) -> f32 {
        (self.left + indent) / UNITS_PER_INCH
    }

    fn right(&self, indent: f32) -> f32 {
        (self.right - indent) / UNITS_PER_INCH
    }

    fn left_indent(&self, inches: f32) -> f32 {
        inches * UNITS_PER_INCH - self.left
    }

    fn right_indent(&self, inches: f32) -> f32 {
        self.right - inches * UNITS_PER_INCH
    }
}

pub(super) fn element_name(name: &str) -> &str {
    match name.trim().to_ascii_lowercase().as_str() {
        "normal text" | "general" => "General",
        "scene heading" | "scene" | "slugline" => "Scene Heading",
        "action" | "description" => "Action",
        "character" => "Character",
        "parenthetical" => "Parenthetical",
        "dialogue" | "dialog" => "Dialogue",
        "transition" => "Transition",
        "shot" => "Shot",
        "centered" | "centered text" => "Centered",
        "lyrics" | "lyric" => "Lyrics",
        "cast list" => "Cast List",
        "new act" => "New Act",
        "end of act" => "End of Act",
        "outline body" | "synopsis" => "Outline Body",
        "section" | "outline 1" => "Outline 1",
        "outline 2" => "Outline 2",
        "outline 3" => "Outline 3",
        "outline 4" => "Outline 4",
        "page break" | "pagebreak" => "Page Break",
        _ => name.trim(),
    }
}

pub(super) fn element_kind(name: &str) -> Option<Element> {
    Some(match element_name(name) {
        "Scene Heading" => Element::SceneHeading,
        "Action" => Element::Action,
        "Character" => Element::Character,
        "Parenthetical" => Element::Parenthetical,
        "Dialogue" => Element::Dialogue,
        "Transition" => Element::Transition,
        "Shot" => Element::Shot,
        "General" | "Cast List" | "New Act" | "End of Act" | "Act" => Element::General,
        "Centered" => Element::Centered,
        "Lyrics" => Element::Lyrics,
        "Outline Body" => Element::Synopsis,
        "Outline 1" | "Outline 2" | "Outline 3" | "Outline 4" => Element::Section,
        "Page Break" => Element::PageBreak,
        _ => return None,
    })
}

pub(super) fn alignment(value: &str) -> Option<TitleAlignment> {
    match value.to_ascii_lowercase().as_str() {
        "left" => Some(TitleAlignment::Left),
        "center" => Some(TitleAlignment::Center),
        "right" => Some(TitleAlignment::Right),
        "justify" | "full" => Some(TitleAlignment::Justify),
        _ => None,
    }
}

pub(super) fn alignment_name(value: TitleAlignment) -> &'static str {
    match value {
        TitleAlignment::Left => "left",
        TitleAlignment::Center => "center",
        TitleAlignment::Right => "right",
        TitleAlignment::Justify => "justify",
    }
}

pub(super) fn emphasis(node: Option<&Node>, inherited: TextStyle) -> TextStyle {
    TextStyle {
        bold: flag(node, "bold").unwrap_or(inherited.bold),
        italic: flag(node, "italic").unwrap_or(inherited.italic),
        underline: flag(node, "underline").unwrap_or(inherited.underline),
        strikethrough: flag(node, "strikethrough").unwrap_or(inherited.strikethrough),
        highlight: false,
    }
}

fn inherited_kind<'a>(mut name: &'a str, styles: &[(&str, &'a Node)]) -> Element {
    for _ in 0..styles.len() {
        if let Some(kind) = element_kind(name) {
            return kind;
        }
        let Some(base) = styles
            .iter()
            .find(|(n, _)| *n == name)
            .and_then(|(_, node)| base_style(Some(node)))
        else {
            break;
        };
        name = element_name(base);
    }
    element_kind(name).unwrap_or(Element::Action)
}

pub(super) fn read_definitions(root: &Node, geometry: &Geometry) -> Vec<ElementDefinition> {
    let mut defs = standard_elements();
    let Some(container) = root.child("styles") else {
        return defs;
    };
    let styles: Vec<_> = container
        .elements()
        .filter(|n| n.name == "style")
        .filter_map(|n| Some((element_name(n.attr("name")?), n)))
        .filter(|(name, _)| {
            !name.is_empty()
                && name.len() <= 64
                && !name.contains(['\n', '\r', '\0'])
                && *name != "(Title Page Text)"
        })
        .take(128)
        .collect();
    for (name, node) in &styles {
        let kind = inherited_kind(name, &styles);
        let existing = defs.iter().position(|d| d.name == *name);
        let mut def = existing
            .map(|i| defs[i].clone())
            .unwrap_or_else(|| ElementDefinition {
                name: (*name).into(),
                paginate_as: kind,
                next_element: default_element_name(kind.after_enter()).into(),
                ..Default::default()
            });

        let n = Some(*node);
        def.font_size = number(n, "size")
            .filter(|v| (6.0..=36.0).contains(v))
            .unwrap_or(def.font_size);
        // Missing text attributes on a native style denote plain text.
        def.style = emphasis(n, TextStyle::default());
        let legacy_caps = node
            .attr("effects")
            .and_then(|v| v.parse::<u32>().ok())
            .map(|bits| bits & 1 != 0);
        def.uppercase = flag(n, "allcaps").or(legacy_caps).unwrap_or(def.uppercase);
        def.alignment = node
            .attr("align")
            .and_then(alignment)
            .unwrap_or(def.alignment);
        def.spacing = number(n, "linespacing")
            .filter(|v| (0.5..=3.0).contains(v))
            .unwrap_or(def.spacing);
        def.space_before = number(n, "spacebefore")
            .filter(|v| (0.0..=6.0).contains(v))
            .unwrap_or(def.space_before);
        def.start_new_page = flag(n, "pagebreakbefore").unwrap_or(def.start_new_page);
        def.first_line_indent =
            number(n, "firstlineindent").map_or(0.0, |v| (v / UNITS_PER_INCH).clamp(-8.5, 8.5));
        if let Some(enter) = node.attr("style_enter") {
            def.next_element = element_name(enter).into();
        }
        def.left = geometry
            .left(number(n, "leftindent").unwrap_or_default())
            .clamp(0.0, 8.25);
        def.right = geometry
            .right(number(n, "rightindent").unwrap_or_default())
            .clamp(0.25, 8.5);
        def.right = def.right.max(def.left + 0.25);

        if let Some(index) = existing {
            defs[index] = def;
        } else if defs.len() < 128 {
            defs.push(def);
        }
    }
    let names: std::collections::BTreeSet<_> = defs.iter().map(|d| d.name.clone()).collect();
    for def in &mut defs {
        if !names.contains(&def.next_element) {
            def.next_element = "Action".into();
        }
    }
    defs
}

pub(super) fn read_override(
    node: Option<&Node>,
    kind: Element,
    geometry: &Geometry,
    font_size: f32,
) -> Option<ParagraphFormatOverride> {
    let milli_inches = |inches: f32| (inches.clamp(-85.0, 85.0) * 1000.0).round() as i32;
    let alignment = attr(node, "align").and_then(alignment);
    let format = ParagraphFormatOverride {
        alignment: alignment
            .filter(|v| !(kind == Element::Centered && *v == TitleAlignment::Center)),
        first_indent_milli_inches: number(node, "firstlineindent")
            .map(|v| milli_inches(v / UNITS_PER_INCH)),
        left_indent_milli_inches: number(node, "leftindent")
            .map(|v| milli_inches(geometry.left(v))),
        right_indent_milli_inches: number(node, "rightindent")
            .map(|v| milli_inches(geometry.right(v))),
        space_before_centi_points: number(node, "spacebefore")
            .map(|v| (v * font_size * 100.0).clamp(-21_600.0, 21_600.0).round() as i32),
        spacing_hundredths: number(node, "linespacing")
            .filter(|v| (0.5..=3.0).contains(v))
            .map(|v| (v * 100.0).round() as u16),
        starts_new_page: flag(node, "pagebreakbefore").filter(|_| kind != Element::PageBreak),
        ..Default::default()
    };
    (format != ParagraphFormatOverride::default()).then_some(format)
}

pub(super) fn write_override(
    out: &mut String,
    paragraph: &Paragraph,
    doc: &Document,
    geometry: &Geometry,
) {
    let format = paragraph.format_override.as_ref();
    let align = format.and_then(|f| f.alignment).or_else(|| {
        (paragraph.kind == Element::Centered && paragraph.definition.is_none())
            .then_some(TitleAlignment::Center)
    });
    if let Some(align) = align {
        put_attr(out, "align", alignment_name(align));
    }
    if paragraph.kind == Element::PageBreak {
        put_attr(out, "pagebreakbefore", "1");
    } else if let Some(page_break) = format.and_then(|f| f.starts_new_page) {
        put_attr(out, "pagebreakbefore", if page_break { "1" } else { "0" });
    }
    let Some(format) = format else { return };
    let font_size = doc.element_format_ref(paragraph).font_size;
    for (key, value) in [
        (
            "firstlineindent",
            format
                .first_indent_milli_inches
                .map(|v| v as f32 / 1000.0 * UNITS_PER_INCH),
        ),
        (
            "leftindent",
            format
                .left_indent_milli_inches
                .map(|v| geometry.left_indent(v as f32 / 1000.0)),
        ),
        (
            "rightindent",
            format
                .right_indent_milli_inches
                .map(|v| geometry.right_indent(v as f32 / 1000.0)),
        ),
        (
            "spacebefore",
            format
                .space_before_centi_points
                .map(|v| v as f32 / 100.0 / font_size),
        ),
        (
            "linespacing",
            format.spacing_hundredths.map(|v| f32::from(v) / 100.0),
        ),
    ] {
        if let Some(value) = value {
            put_num(out, key, value);
        }
    }
}

fn osf_name(name: &str) -> &str {
    if name == "General" {
        "Normal Text"
    } else {
        name
    }
}

fn kind_style(kind: Element) -> &'static str {
    match kind {
        Element::Section => "Outline 1",
        Element::Synopsis => "Outline Body",
        Element::PageBreak | Element::Centered => "Action",
        _ => osf_name(kind.label()),
    }
}

pub(super) fn paragraph_style(p: &Paragraph) -> &str {
    p.definition
        .as_deref()
        .map_or_else(|| kind_style(p.kind), osf_name)
}

pub(super) fn write_definitions(out: &mut String, doc: &Document, geometry: &Geometry) {
    let fallback = standard_elements();
    out.push_str("  <styles>\n");
    for (builtin_index, default) in fallback.iter().enumerate() {
        let def = doc.element_definition(&default.name).unwrap_or(default);
        write_definition(
            out,
            doc,
            def,
            geometry,
            (builtin_index < 8).then_some(builtin_index),
        );
    }
    for def in &doc.element_definitions {
        if def.name != "(Title Page Text)" && !fallback.iter().any(|d| d.name == def.name) {
            write_definition(out, doc, def, geometry, None);
        }
    }
    out.push_str(concat!(
        "    <style name=\"(Title Page Text)\" basestyle=\"Normal Text\" leftindent=\"-127\"/>\n",
        "    <header_style basestyle=\"Normal Text\"/>\n",
        "    <footer_style basestyle=\"Normal Text\"/>\n",
        "  </styles>\n",
    ));
}

fn write_definition(
    out: &mut String,
    doc: &Document,
    def: &ElementDefinition,
    geometry: &Geometry,
    builtin_index: Option<usize>,
) {
    out.push_str("    <style");
    let name = osf_name(&def.name);
    put_attr(out, "name", name);
    if let Some(index) = builtin_index {
        put_attr(out, "builtin", "1");
        put_attr(out, "builtin_index", &index.to_string());
    }
    let kind = def.kind();
    let base = if builtin_index.is_some()
        || matches!(
            name,
            "Outline Body" | "Outline 1" | "Outline 2" | "Outline 3" | "Outline 4"
        ) {
        "Normal Text"
    } else {
        kind_style(kind)
    };
    if base != name {
        put_attr(out, "basestyle", base);
    }
    put_attr(out, "style_enter", osf_name(&def.next_element));
    if builtin_index.is_some() {
        put_attr(out, "style_tab_before", kind_style(kind.before_tab()));
        put_attr(out, "style_tab_after", kind_style(kind.after_tab()));
    }
    put_attr(out, "font", &doc.more_continues.font_family);
    put_num(out, "size", def.font_size);
    let mut style = def.style;
    if name == "Scene Heading" {
        style.bold = doc.writer_preferences.bold_scene_headings;
        style.underline = doc.writer_preferences.underline_scene_headings;
    }
    write_emphasis(out, style, true);
    put_attr(out, "align", alignment_name(def.alignment));
    put_attr(out, "allcaps", if def.uppercase { "1" } else { "0" });
    put_num(out, "spacebefore", def.space_before);
    put_num(out, "linespacing", def.spacing);
    put_num(out, "leftindent", geometry.left_indent(def.left));
    put_num(out, "rightindent", geometry.right_indent(def.right));
    if def.first_line_indent != 0.0 {
        put_num(
            out,
            "firstlineindent",
            def.first_line_indent * UNITS_PER_INCH,
        );
    }
    if def.start_new_page {
        put_attr(out, "pagebreakbefore", "1");
    }
    if name == "New Act" {
        put_attr(out, "actbreak", "1");
    }
    if matches!(
        kind,
        Element::SceneHeading | Element::Character | Element::Parenthetical | Element::Shot
    ) {
        put_attr(out, "keepwithnext", "1");
    }
    if name == "Scene Heading" {
        super::write_scene_number_style(out, doc);
    }
    out.push_str("/>\n");
}
