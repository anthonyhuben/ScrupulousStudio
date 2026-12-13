//! Native FDX fields derived from the screenplay and its layout.
use super::{Child, Node, Result, default_header_and_footer, invalid, text};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use scrupulous_studio_doc::{Document, Element, Id, Paragraph, character_name};
use scrupulous_studio_layout::PageMetrics;
use std::collections::{BTreeMap, BTreeSet};
use uuid::{Builder, Uuid};

#[derive(serde::Deserialize)]
pub(super) struct PrivateData {
    #[serde(flatten)]
    pub document: Document,
    #[serde(default)]
    pub fdx_paragraph_uuids: BTreeMap<String, Id>,
    #[serde(default)]
    pub fdx_note_ids: BTreeMap<String, Id>,
}

pub(super) fn read_private_data(node: &Node) -> Result<PrivateData> {
    let mut data: PrivateData = match node.attr("Version") {
        Some("1" | "2") => serde_json::from_str(&node.text()).map_err(invalid)?,
        Some("3") if node.attr("Encoding") == Some("gzip+base64") => {
            let bytes = STANDARD.decode(node.text().trim()).map_err(invalid)?;
            crate::decode_native_json(&bytes).map_err(invalid)?
        }
        _ => {
            return Err(invalid(
                "unsupported Scrupulous metadata version or encoding",
            ));
        }
    };
    data.document
        .migrate_production(node.attr("Version") == Some("1"));
    if data.document.fdx_source.is_some() {
        return Err(invalid("nested FDX source in metadata"));
    }
    data.document.validate()?;
    Ok(data)
}

pub(super) fn private_data(
    document: &Document,
    paragraph_uuids: BTreeMap<String, Id>,
    note_ids: BTreeMap<String, Id>,
) -> Result<Node> {
    let mut metadata = document.clone();
    metadata.fdx_source = None;
    metadata.highland_source = None;
    if !document.writer_preferences.save_cursor_position {
        metadata.saved_cursor_position = None;
    }
    let paragraphs = std::mem::take(&mut metadata.paragraphs);
    let mut json = serde_json::to_value(&metadata).map_err(invalid)?;
    let defaults = serde_json::to_value(Paragraph::default()).map_err(invalid)?;
    let paragraphs = paragraphs
        .iter()
        .map(|paragraph| {
            let mut json = serde_json::to_value(paragraph).map_err(invalid)?;
            if let Some(fields) = json.as_object_mut() {
                // Version 2 readers already deserialize missing fields with these defaults.
                // The field-level default for style_override differs from Paragraph::default().
                fields.retain(|name, value| {
                    matches!(name.as_str(), "id" | "style_override")
                        || defaults.get(name) != Some(value)
                });
            }
            Ok(json)
        })
        .collect::<Result<Vec<_>>>()?;
    json["paragraphs"] = paragraphs.into();
    if !paragraph_uuids.is_empty() {
        json["fdx_paragraph_uuids"] = serde_json::to_value(paragraph_uuids).map_err(invalid)?;
    }
    if !note_ids.is_empty() {
        json["fdx_note_ids"] = serde_json::to_value(note_ids).map_err(invalid)?;
    }
    let mut extra = Node::new("ScriptCraftData");
    extra.set(super::spelling::NATIVE_IGNORED_WORDS, "Yes");
    let text = json.to_string();
    if text.len() >= 16 * 1024 {
        let encoded = STANDARD.encode(crate::encode_native_json(&json).map_err(invalid)?);
        if encoded.len() + r#" Encoding="gzip+base64""#.len() < text.len() {
            extra.set("Version", "3");
            extra.set("Encoding", "gzip+base64");
            extra.children.push(Child::Text(encoded));
            return Ok(extra);
        }
    }
    extra.set("Version", "2");
    extra.children.push(Child::Text(text));
    Ok(extra)
}

pub(super) fn plain_paragraph(left: &str, right: &str) -> Node {
    let mut p = Node::new("Paragraph");
    for (name, value) in [
        ("Alignment", "Left"),
        ("FirstIndent", "0.00"),
        ("Leading", "Regular"),
        ("LeftIndent", left),
        ("RightIndent", right),
        ("SpaceBefore", "0"),
        ("Spacing", "1"),
        ("StartsNewPage", "No"),
    ] {
        p.set(name, value);
    }
    p
}

pub(super) fn title_page() -> Node {
    let mut page = Node::new("TitlePage");
    let mut header_footer = default_header_and_footer();
    for part in header_footer.elements_mut() {
        let is_header = part.name == "Header";
        for p in part.elements_mut() {
            if is_header {
                p.children.retain(|child| {
                    !matches!(child, Child::Element(run) if run.name == "Text" && text(run).trim().is_empty())
                });
            }
            for run in p.elements_mut() {
                run.set("Font", "Courier Final Draft");
                fill_font_spec(run);
            }
        }
    }
    page.put(header_footer);
    let mut content = Node::new("Content");
    content.put(plain_paragraph("1.00", "7.50"));
    page.put(content);
    let mut state = Node::new("TextState");
    state.set("Scaling", "75");
    state.set("Selection", "0,0");
    state.set("ShowInvisibles", "No");
    page.put(state);
    page
}

pub(super) fn fill_font_spec(font: &mut Node) {
    fill_font_defaults(font, false);
}

const FONT_COLORS: [(&str, &str); 2] =
    [("Background", "#FFFFFFFFFFFF"), ("Color", "#000000000000")];

pub(super) fn fill_font_defaults(font: &mut Node, revision6: bool) {
    for (name, value) in [("AdornmentStyle", "0"), ("RevisionID", "0"), ("Style", "")] {
        if font.attr(name).is_none() {
            font.set(name, value);
        }
    }
    if !revision6 {
        for (name, value) in FONT_COLORS {
            if font.attr(name).is_none() {
                font.set(name, value);
            }
        }
    }
}

pub(super) fn translate_typography(root: &mut Node, revision6: bool) {
    if let Some(layout) = root.elements_mut().find(|node| node.name == "PageLayout") {
        for (name, value) in [
            ("BackgroundColor", "#FFFFFFFFFFFF"),
            ("ForegroundColor", "#000000000000"),
        ] {
            if revision6 && layout.attr(name) == Some(value) {
                layout.remove(name);
            } else if !revision6 && layout.attr(name).is_none() {
                layout.set(name, value);
            }
        }
    }

    fn visit(node: &mut Node, revision6: bool, translate_courier: bool) {
        if matches!(node.name.as_str(), "FontSpec" | "Text" | "DynamicLabel") {
            for (name, value) in FONT_COLORS {
                if revision6 && node.attr(name) == Some(value) {
                    node.remove(name);
                } else if !revision6 && node.attr(name).is_none() {
                    node.set(name, value);
                }
            }
            if translate_courier
                && node.attr("Size") == Some("12")
                && node.attr("Style").is_none_or(str::is_empty)
                && FONT_COLORS
                    .iter()
                    .all(|(key, value)| node.attr(key).is_none_or(|color| color == *value))
            {
                let (old, new) = if revision6 {
                    ("Courier Prime", "Courier Final Draft")
                } else {
                    ("Courier Final Draft", "Courier Prime")
                };
                if node.attr("Font") == Some(old) {
                    node.set("Font", new);
                }
            }
        }
        for child in node.elements_mut() {
            visit(child, revision6, translate_courier);
        }
    }

    for section in root.elements_mut() {
        match section.name.as_str() {
            "HeaderAndFooter" | "SceneNumberOptions" => visit(section, revision6, true),
            "ElementSettings" | "MoresAndContinueds" | "SplitState" => {
                visit(section, revision6, false);
            }
            "TitlePage" => {
                if let Some(header) = section.elements_mut().find(|n| n.name == "HeaderAndFooter") {
                    visit(header, revision6, false);
                }
            }
            _ => {}
        }
    }
}

pub(super) fn uses_paragraph_type(node: &Node, name: &str) -> bool {
    node.name == "Paragraph" && node.attr("Type") == Some(name)
        || node
            .elements()
            .any(|child| uses_paragraph_type(child, name))
}

pub(super) fn rename_element_type(node: &mut Node, old: &str, new: &str) {
    let keys: &[&str] = match node.name.as_str() {
        "ElementSettings" | "ParagraphSpec" | "Lane" => &["Type"],
        "Behavior" => &["ReturnKey", "TabKey"],
        // Both versions use the original outline names in macro alias activation
        // lists, even when revision 6 displays the renamed element definitions.
        "Macro" => &["Element"],
        _ => &[],
    };
    for &key in keys {
        if node.attr(key) == Some(old) {
            node.set(key, new);
        }
    }
    for child in node.elements_mut() {
        rename_element_type(child, old, new);
    }
}

pub(super) fn complete_native_settings(root: &mut Node, revision6: bool) {
    let elements: Vec<_> = root
        .elements()
        .filter(|section| section.name == "ElementSettings")
        .filter_map(|section| section.attr("Type").map(str::to_owned))
        .collect();
    for section in root.elements_mut() {
        match section.name.as_str() {
            "ElementSettings" => {
                for setting in section.elements_mut() {
                    match setting.name.as_str() {
                        "FontSpec" => fill_font_defaults(setting, revision6),
                        "ParagraphSpec" => {
                            if setting.attr("Leading").is_none() {
                                setting.set("Leading", "Regular");
                            }
                            for name in ["FirstIndent", "LeftIndent", "RightIndent"] {
                                pad_decimal(setting, name);
                            }
                        }
                        "Behavior" if setting.attr("WinShortcut").is_none() => {
                            if let Some(shortcut) = setting.attr("Shortcut").map(str::to_owned) {
                                setting.set("WinShortcut", shortcut);
                            }
                        }
                        _ => {}
                    }
                }
            }
            "Actors" => {
                for actor in section.elements_mut().filter(|node| node.name == "Actor") {
                    if actor.attr("WinVoice").is_none() {
                        actor.set("WinVoice", "");
                    }
                }
            }
            "SplitState" => {
                for panel in section
                    .elements_mut()
                    .filter(|node| node.name == "ScriptPanel")
                {
                    for font in panel.elements_mut().filter(|node| node.name == "FontSpec") {
                        fill_font_defaults(font, revision6);
                    }
                }
            }
            "SceneNumberOptions" => {
                for font in section
                    .elements_mut()
                    .filter(|node| node.name == "FontSpec")
                {
                    fill_font_defaults(font, revision6);
                }
            }
            "HeaderAndFooter" => complete_header_fonts(section, revision6),
            "PageLayout" => {
                if let Some(page) = section.elements_mut().find(|node| node.name == "PageSize") {
                    for name in ["Height", "Width"] {
                        pad_decimal(page, name);
                    }
                }
            }
            "Watermarking" => {
                if let Some(distribution) = section
                    .elements_mut()
                    .find(|node| node.name == "Distribution")
                    && distribution.child("Name").is_none()
                {
                    distribution.put(Node::new("Name"));
                }
            }
            "Macros" => complete_macros(section, &elements),
            "TagData" => complete_ids(section, "TagCategories", "TagCategory", "Id"),
            "Characters" => {
                for node in section.elements_mut() {
                    match node.name.as_str() {
                        "CharacterTraitData" => complete_ids(node, "Traits", "Trait", "ID"),
                        "ChartOptions"
                            if node.attr("Identifier") == Some("InclusivityAnalysis")
                                && node.child("FilterSets").is_none() =>
                        {
                            node.put(Node::new("FilterSets"));
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}

fn pad_decimal(node: &mut Node, name: &str) {
    if let Some(value) = node.attr(name).and_then(|value| value.parse::<f64>().ok())
        && value.is_finite()
    {
        let rounded = format!("{value:.2}");
        if rounded.parse::<f64>().ok() == Some(value) {
            node.set(name, rounded);
        }
    }
}

fn complete_header_fonts(section: &mut Node, revision6: bool) {
    for part in section
        .elements_mut()
        .filter(|node| matches!(node.name.as_str(), "Header" | "Footer"))
    {
        for paragraph in part.elements_mut().filter(|node| node.name == "Paragraph") {
            for run in paragraph
                .elements_mut()
                .filter(|node| matches!(node.name.as_str(), "Text" | "DynamicLabel"))
            {
                fill_font_defaults(run, revision6);
            }
        }
    }
}

fn complete_macros(section: &mut Node, elements: &[String]) {
    for mac in section.elements_mut().filter(|node| node.name == "Macro") {
        if mac.child("Alias").is_some() {
            continue;
        }
        let mut alias = Node::new("Alias");
        for (key, value) in [
            ("Confirm", "No"),
            ("MatchCase", "No"),
            ("SmartReplace", "Yes"),
            ("Text", ""),
            ("WordOnly", "No"),
        ] {
            alias.set(key, value);
        }
        for name in elements {
            let mut activation = Node::new("ActivateIn");
            activation.set("Element", name);
            alias.children.push(Child::Element(activation));
        }
        mac.put(alias);
    }
}

fn complete_ids(section: &mut Node, container: &str, element: &str, key: &str) {
    if let Some(list) = section.elements_mut().find(|node| node.name == container) {
        for (index, node) in list
            .elements_mut()
            .filter(|node| node.name == element)
            .enumerate()
        {
            if node
                .attr("ID")
                .or_else(|| node.attr("Id"))
                .is_none_or(str::is_empty)
            {
                let name = node.attr("Name").unwrap_or_default();
                let id = metadata_id(&format!("Scrupulous/FDX/{element}/{index}/{name}"));
                node.set(key, id.to_string());
            }
        }
    }
}

pub(super) fn metadata_id(key: &str) -> Uuid {
    // FNV-1a 128 produces the stable, non-security payload for a custom UUID.
    let hash = key
        .bytes()
        .fold(0x6c62272e07bb014262b821756295c58du128, |hash, byte| {
            (hash ^ u128::from(byte)).wrapping_mul(0x0000000001000000000000000000013b)
        });
    Builder::from_custom_bytes(hash.to_be_bytes()).into_uuid()
}

pub(super) fn has_legacy_scene_measurements(root: &Node) -> bool {
    // Older Scrupulous exports wrote derived scene positions and a tag catalog
    // with numbers alone. The caller also checks for Scrupulous paragraph IDs.
    root.child("Characters")
        .and_then(|node| node.child("ChartOptions"))
        .is_some_and(|node| node.child("FilterSets").is_none())
        && root
            .child("TagData")
            .and_then(|node| node.child("TagCategories"))
            .is_some_and(|categories| {
                categories.child("TagCategory").is_some()
                    && categories
                        .elements()
                        .filter(|node| node.name == "TagCategory")
                        .all(|node| node.attr("Id").is_none() && node.attr("ID").is_none())
            })
}

pub(super) fn write_page_goal(root: &mut Node, page_goal: usize) {
    let mut target = root
        .child("TargetScriptLength")
        .cloned()
        .unwrap_or_else(|| Node::new("TargetScriptLength"));
    if target
        .text()
        .trim()
        .parse::<usize>()
        .ok()
        .filter(|&pages| pages > 0)
        != Some(page_goal)
    {
        target
            .children
            .retain(|child| !matches!(child, Child::Text(_)));
        target
            .children
            .insert(0, Child::Text(page_goal.to_string()));
    }
    if root.child("TargetScriptLength").is_some() {
        root.put(target);
    } else {
        let index = root
            .children
            .iter()
            .position(|child| matches!(child, Child::Element(node) if node.name == "ListItems"))
            .unwrap_or(root.children.len());
        root.children.insert(index, Child::Element(target));
    }
}

pub(super) fn write_dual_dialogue_defaults(
    content: &mut Node,
    revision6: bool,
    source_revision6: bool,
) {
    let mut format = plain_paragraph("1.50", "7.50");
    format.set("SpaceBefore", "13");
    for child in &mut content.children {
        let Child::Element(node) = child else {
            continue;
        };
        if node.name == "DualDialogue" {
            let mut wrapper = Node::new("Paragraph");
            wrapper.set("Type", "General");
            let group = std::mem::replace(node, wrapper);
            node.put(group);
        }
        if node.name == "Paragraph" && node.child("DualDialogue").is_some() {
            for (name, value) in &format.attrs {
                if revision6 && !source_revision6 && node.attr(name) == Some(value) {
                    node.remove(name);
                } else if !revision6 && node.attr(name).is_none() {
                    node.set(name, value);
                }
            }
        }
        let group = if node.name == "DualDialogue" {
            Some(node)
        } else {
            node.elements_mut()
                .find(|child| child.name == "DualDialogue")
        };
        if let Some(group) = group
            && group.child("SpellCheckIgnoreLists").is_none()
        {
            let mut lists = Node::new("SpellCheckIgnoreLists");
            lists.put(Node::new("IgnoredRanges"));
            lists.put(Node::new("IgnoredWords"));
            group.children.insert(0, Child::Element(lists));
        }
    }
}

pub(super) fn write_cast(root: &mut Node, characters: &BTreeSet<String>) {
    let mut cast = root
        .child("Cast")
        .cloned()
        .unwrap_or_else(|| Node::new("Cast"));
    let actor = cast
        .child("Narrator")
        .and_then(|n| n.attr("Actor"))
        .filter(|actor| !actor.is_empty())
        .or_else(|| root.child("Actors")?.child("Actor")?.attr("Name"))
        .map(str::to_owned);
    let Some(actor) = actor else { return };
    if cast
        .child("Narrator")
        .and_then(|n| n.attr("Actor"))
        .is_none_or(str::is_empty)
        && !actor.is_empty()
    {
        let mut narrator = cast
            .child("Narrator")
            .cloned()
            .unwrap_or_else(|| Node::new("Narrator"));
        narrator.set("Actor", &actor);
        cast.put(narrator);
    }
    let mut names: BTreeSet<_> = cast
        .elements()
        .filter(|member| member.name == "Member")
        .filter_map(|member| member.attr("Character").map(str::to_uppercase))
        .collect();
    for name in characters {
        if names.insert(name.clone()) {
            let mut member = Node::new("Member");
            member.set("Character", name);
            member.set("Actor", &actor);
            cast.children.push(Child::Element(member));
        }
    }
    root.put(cast);
}

fn scene_characters(paragraphs: &[Paragraph]) -> BTreeMap<Id, BTreeSet<String>> {
    let mut scenes = BTreeMap::<Id, BTreeSet<String>>::new();
    let mut characters = None;
    for p in paragraphs {
        match p.kind {
            Element::SceneHeading => characters = Some(scenes.entry(p.id).or_default()),
            Element::Character if let Some(names) = &mut characters => {
                let name = character_name(&p.text);
                if !name.is_empty() {
                    names.insert(name);
                }
            }
            _ => {}
        }
    }
    scenes
}

struct SceneMeasure {
    page: String,
    content_height: f32,
}

fn scene_measures(document: &Document, metrics: PageMetrics) -> BTreeMap<Id, SceneMeasure> {
    let mut scene_ids = BTreeMap::new();
    let mut heading_spacing = BTreeMap::new();
    let mut heading = None;
    for p in &document.paragraphs {
        if p.kind == Element::SceneHeading {
            heading = Some(p.id);
            let format = document.element_format_ref(p);
            heading_spacing.insert(
                p.id,
                format.space_before * format.font_size * metrics.leading_scale,
            );
        }
        if let Some(heading) = heading {
            scene_ids.insert(p.id, heading);
        }
    }
    let mut measures = BTreeMap::<Id, SceneMeasure>::new();
    let layout = scrupulous_studio_layout::paginate_with_metrics(document, metrics);
    for page in &layout.pages {
        let mut spans = BTreeMap::<Id, (f32, f32)>::new();
        for line in page
            .lines
            .iter()
            .filter(|line| !line.generated && line.line_height > 0.0)
        {
            if let Some(&id) = scene_ids.get(&line.paragraph) {
                let span = spans.entry(id).or_insert((line.y, line.y));
                span.0 = span.0.min(line.y);
                span.1 = span.1.max(line.y + line.line_height);
            }
        }
        for (id, (start, end)) in spans {
            // Count the scene's own heading separation and occupied rows, including
            // the gaps between paragraphs. Sheet breaks can leave unused space that
            // belongs to pagination rather than to the scene's production length.
            let scene = measures.entry(id).or_insert_with(|| SceneMeasure {
                page: page.label.clone(),
                content_height: heading_spacing[&id],
            });
            scene.content_height += end - start;
        }
    }
    measures
}

fn scene_length(measure: &SceneMeasure, body_height: f32) -> String {
    let eighths = (measure.content_height * 8.0 / body_height).ceil().max(1.0) as u32;
    match (eighths / 8, eighths % 8) {
        (0, eighths) => format!("{eighths}/8"),
        (pages, 0) => pages.to_string(),
        (pages, eighths) => format!("{pages} {eighths}/8"),
    }
}

pub(super) fn write_scenes(
    document: &Document,
    root: &Node,
    content: &mut Node,
    refresh_pagination: bool,
    original_paragraphs: &[Paragraph],
    preserved_scene_arcs: &BTreeSet<Id>,
) {
    let characters = scene_characters(&document.paragraphs);
    if characters.is_empty() {
        return;
    }
    let mut metrics =
        scrupulous_studio_layout::PrintSettings::for_document(document).page_metrics(document);
    if root.attr("Version") == Some("5")
        && root
            .child("PageLayout")
            .and_then(|layout| layout.attr("DocumentLeading"))
            == Some("Normal")
    {
        // The revision 5 and 6 fixtures use different line advances for Normal leading.
        // This affects derived FDX scene measurements, independent of Studio's print layout.
        metrics.leading_scale = 13.0 / 12.0;
    }
    let incomplete = content
        .elements()
        .filter_map(|p| p.child("SceneProperties"))
        .any(|scene| {
            missing_scene_measurement(scene, "Page") || missing_scene_measurement(scene, "Length")
        });
    let measures = if refresh_pagination || incomplete {
        scene_measures(document, metrics)
    } else {
        BTreeMap::new()
    };
    let body_height = metrics.body_height(document.paper.size().1);
    let original_characters = scene_characters(original_paragraphs);
    for p in content.elements_mut().filter(|p| p.name == "Paragraph") {
        let Some(id) = p.attr("ScriptCraftId").and_then(|id| id.parse::<Id>().ok()) else {
            continue;
        };
        let Some(names) = characters.get(&id) else {
            continue;
        };
        let Some(scene) = p.elements_mut().find(|node| node.name == "SceneProperties") else {
            continue;
        };
        if let Some(measure) = measures.get(&id) {
            if refresh_pagination || missing_scene_measurement(scene, "Page") {
                scene.set("Page", &measure.page);
            }
            if (refresh_pagination || missing_scene_measurement(scene, "Length"))
                && !(scene.attr("Length") == Some("0") && scene.attr("Locked") == Some("Yes"))
            {
                scene.set("Length", scene_length(measure, body_height));
            }
        }
        if missing_scene_measurement(scene, "Page") {
            scene.set("Page", "1");
        }
        if missing_scene_measurement(scene, "Length") {
            scene.set("Length", "1/8");
        }
        if scene.attr("Title").is_none() {
            scene.set("Title", "");
        }
        let original_names = original_characters
            .get(&id)
            .filter(|_| preserved_scene_arcs.contains(&id));
        if original_names.is_some_and(|original| names.is_subset(original)) {
            continue;
        }
        let mut beats = scene
            .child("SceneArcBeats")
            .cloned()
            .unwrap_or_else(|| Node::new("SceneArcBeats"));
        let mut existing: BTreeSet<_> = beats
            .elements()
            .filter(|node| node.name == "CharacterArcBeat")
            .filter_map(|node| node.attr("Name").map(str::to_uppercase))
            .collect();
        for name in names
            .iter()
            .filter(|name| original_names.is_none_or(|original| !original.contains(*name)))
        {
            if existing.insert(name.clone()) {
                let mut beat = Node::new("CharacterArcBeat");
                beat.set("Name", name);
                beat.put(plain_paragraph("0.00", "1.39"));
                beats.children.push(Child::Element(beat));
            }
        }
        scene.put(beats);
    }
}

fn missing_scene_measurement(scene: &Node, attribute: &str) -> bool {
    scene
        .attr(attribute)
        .is_none_or(|value| value.trim().is_empty())
}
