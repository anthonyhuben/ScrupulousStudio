//! Native production XML, verified against standard FDX save fixtures.
mod omissions;

pub(super) use omissions::{collapse_omissions, expand_omissions, omitted_placeholder_text};

use super::positions::{self, Locations, index, locations, remap};
use super::{Child, Node, style, style_name};
use scrupulous_studio_doc::{
    Color, DeletionMark, Document, Id, LockedPage, NumberScheme, RevisionDisplay, RevisionRange,
};
use std::collections::{BTreeMap, VecDeque};
fn yes(value: bool) -> &'static str {
    if value { "Yes" } else { "No" }
}
pub(super) fn parse_color(value: &str) -> Option<Color> {
    let s = value.strip_prefix('#')?;
    if (s.len() != 12 && s.len() != 6) || !s.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let step = s.len() / 3;
    let channel = |i| {
        u16::from_str_radix(&s[i * step..(i + 1) * step], 16)
            .ok()
            .map(|n| if step == 4 { (n / 257) as u8 } else { n as u8 })
    };
    Some(Color(channel(0)?, channel(1)?, channel(2)?))
}
pub(super) fn encoded_color(c: Color) -> String {
    format!(
        "#{:04X}{:04X}{:04X}",
        u16::from(c.0) * 257,
        u16::from(c.1) * 257,
        u16::from(c.2) * 257
    )
}
fn encode_color(n: &mut Node, key: &str, c: Color) {
    if n.attr(key).and_then(parse_color) != Some(c) {
        n.set(key, encoded_color(c));
    }
}

fn anchor(d: &Document, locations: &Locations<'_>, position: usize) -> Option<(Id, usize)> {
    let (id, _, relative, text) = positions::anchor(locations, position)?;
    let offset = positions::scalar_offset(text, relative)?;
    Some((
        id,
        offset.min(d.paragraph(id).map_or(0, |p| p.text.chars().count())),
    ))
}
fn position(d: &Document, entries: &Locations<'_>, id: Id, offset: usize) -> usize {
    if let Some((_, start, text)) = entries.iter().find(|(p, _, _)| *p == id) {
        return start
            + text
                .chars()
                .take(offset)
                .map(char::len_utf16)
                .sum::<usize>();
    }
    // A boundary in an omitted body attaches to the next visible scene.
    let at = d.paragraphs.iter().position(|p| p.id == id).unwrap_or(0);
    d.paragraphs[at..]
        .iter()
        .find_map(|p| {
            entries
                .iter()
                .find(|(id, _, _)| *id == p.id)
                .map(|(_, start, _)| *start)
        })
        .unwrap_or_else(|| {
            entries
                .last()
                .map_or(0, |(_, start, text)| start + text.encode_utf16().count())
        })
}

pub(super) fn locked_pages_match(
    document: &Document,
    root: &Node,
    locations: &Locations<'_>,
) -> bool {
    root.child("LockedPages")
        .into_iter()
        .flat_map(Node::elements)
        .filter(|node| node.name == "LockedPage")
        .map(|node| {
            (
                node.attr("PageNumber").unwrap_or("1"),
                node.attr("Position").and_then(|value| value.parse().ok()),
                node.attr("LockLevel")
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(0),
            )
        })
        .eq(document.locked_pages.iter().map(|page| {
            (
                page.label.as_str(),
                Some(position(document, locations, page.paragraph, page.offset)),
                page.level,
            )
        }))
}

const ANCHOR_TABLES: [(&str, &str, &str); 2] = [
    ("LockedPages", "LockedPage", "Position"),
    ("DeletedText", "DeletedTextLocation", "Offset"),
];

pub(super) fn has_text_anchors(root: &Node) -> bool {
    ANCHOR_TABLES.iter().any(|(table, item, _)| {
        root.child(table)
            .is_some_and(|node| node.child(item).is_some())
    })
}

/// Keep the retained production table synchronized when a batch edits the source XML.
pub(super) fn relocate(root: &mut Node, before: &Locations<'_>, after: &Locations<'_>) {
    let after = index(after);
    for (table, item, key) in ANCHOR_TABLES {
        if let Some(table) = root.elements_mut().find(|node| node.name == table) {
            table.children.retain_mut(|child| {
                let Child::Element(node) = child else {
                    return true;
                };
                if node.name != item {
                    return true;
                }
                let pos = node.attr(key).and_then(|s| s.parse().ok());
                let Some(pos) = pos.and_then(|pos| remap(before, &after, pos)) else {
                    return false;
                };
                node.set(key, pos.to_string());
                true
            });
        }
    }
}

pub(super) fn read(root: &Node, d: &mut Document, nodes: &[(&Node, bool)]) -> super::Result<()> {
    if let Some(table) = root.child("Revisions") {
        let mut sets = Vec::new();
        let mut mapping = BTreeMap::new();
        for node in table.elements().filter(|n| n.name == "Revision") {
            let Some(native) = node.attr("ID") else {
                continue;
            };
            if mapping.contains_key(native) {
                return Err(super::invalid("duplicate native revision ID"));
            }
            let name = node.attr("Name").unwrap_or("Revision");
            let mut revision = d
                .revisions
                .iter()
                .find(|r| r.native_id.as_deref() == Some(native) || r.label() == name)
                .cloned()
                .unwrap_or_default();
            if revision.id == 0 {
                revision.id = d.allocate_id()?;
                if let Some((label, date)) = name.rsplit_once(" - ").filter(|(_, date)| {
                    date.len() == 10
                        && date.as_bytes()[4] == b'-'
                        && date.as_bytes()[7] == b'-'
                        && date
                            .chars()
                            .filter(|c| *c != '-')
                            .all(|c| c.is_ascii_digit())
                }) {
                    revision.name = label.into();
                    revision.date = date.into();
                } else {
                    revision.name = name.into();
                }
            }
            revision.native_id = Some(native.into());
            revision.color = node
                .attr("PageColor")
                .and_then(parse_color)
                .unwrap_or(Color(255, 255, 255));
            revision.text_color = node
                .attr("Color")
                .and_then(parse_color)
                .filter(|c| *c != Color(0, 0, 0));
            revision.style = style(node.attr("Style").unwrap_or(""));
            revision.mark = node.attr("Mark").unwrap_or("*").into();
            revision.full_draft = node.attr("FullRevision") == Some("Yes");
            mapping.insert(native.to_owned(), revision.id);
            sets.push(revision);
        }
        d.revisions = sets;
        d.active_revision = table
            .attr("ActiveSet")
            .and_then(|id| mapping.get(id))
            .copied();
        d.revision_settings.enabled = table.attr("RevisionMode") == Some("Yes");
        d.revision_settings.show_page_colors = table.attr("ShowPageColor") == Some("Yes");
        d.revision_settings.mark_location = table
            .attr("Location")
            .and_then(|s| s.parse().ok())
            .unwrap_or(7.75);
        d.revision_settings.display = match table.attr("RevisionsShown") {
            Some("All") => RevisionDisplay::All,
            Some("Collated") => RevisionDisplay::Collated,
            Some("None") => RevisionDisplay::None,
            Some("LastFull" | "SinceFullDraft") => RevisionDisplay::SinceFullDraft,
            _ => RevisionDisplay::Active,
        };
        for (p, (node, _)) in d.paragraphs.iter_mut().zip(nodes) {
            p.revision = None;
            p.revision_ranges.clear();
            p.deletion_marks.clear();
            let mut offset = 0;
            p.omitted = node.attr("ScriptCraftOmitted") == Some("Yes") || p.omitted;
            for run in node.elements().filter(|n| n.name == "Text") {
                let len = run.text().chars().count();
                if let Some(id) = run
                    .attr("RevisionID")
                    .or_else(|| node.attr("RevisionID"))
                    .and_then(|id| mapping.get(id))
                    && len > 0
                {
                    if let Some(previous) = p.revision_ranges.last_mut()
                        && previous.end == offset
                        && previous.revision == *id
                    {
                        previous.end += len;
                    } else {
                        p.revision_ranges.push(RevisionRange {
                            start: offset,
                            end: offset + len,
                            revision: *id,
                        });
                    }
                }
                offset += len;
            }
        }
        if let Some(deleted) = root.child("DeletedText") {
            let locations = locations(root.child("Content"), &d.paragraphs);
            let mut marks = BTreeMap::<Id, Vec<_>>::new();
            for node in deleted.elements() {
                if let Some(position) = node.attr("Offset").and_then(|s| s.parse().ok())
                    && let Some(&revision) = node.attr("RevisionID").and_then(|id| mapping.get(id))
                    && let Some((paragraph, offset)) = anchor(d, &locations, position)
                {
                    marks
                        .entry(paragraph)
                        .or_default()
                        .push(DeletionMark { offset, revision });
                }
            }
            for paragraph in &mut d.paragraphs {
                if let Some(marks) = marks.remove(&paragraph.id) {
                    paragraph.deletion_marks = marks;
                }
            }
        }
    }
    if let Some(n) = root.child("SceneNumberOptions") {
        d.scene_number_settings.scheme = if n.attr("NumberScheme") == Some("A2") {
            NumberScheme::Prefix
        } else {
            NumberScheme::Suffix
        };
        d.scene_number_settings.show_left = n.attr("ShowNumbersOnLeft") != Some("No");
        d.scene_number_settings.show_right = n.attr("ShowNumbersOnRight") != Some("No");
        d.scene_number_settings.left = n
            .attr("LeftLocation")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0.75);
        d.scene_number_settings.right = n
            .attr("RightLocation")
            .and_then(|s| s.parse().ok())
            .unwrap_or(7.38);
    }
    if let Some(n) = root.child("LockedPages") {
        let locations = locations(root.child("Content"), &d.paragraphs);
        d.locked_pages = n
            .elements()
            .filter(|node| node.name == "LockedPage")
            .filter_map(|node| {
                let position = node.attr("Position")?.parse().ok()?;
                let (paragraph, offset) = anchor(d, &locations, position)?;
                Some(LockedPage {
                    paragraph,
                    offset,
                    label: node.attr("PageNumber").unwrap_or("1").into(),
                    level: node
                        .attr("LockLevel")
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0),
                })
            })
            .collect();
    }
    Ok(())
}
fn native_ids(d: &Document) -> BTreeMap<Id, String> {
    let mut used: std::collections::BTreeSet<_> = d
        .revisions
        .iter()
        .filter_map(|r| r.native_id.clone())
        .collect();
    let mut out = BTreeMap::new();
    let mut next = 1;
    for r in &d.revisions {
        let id = if let Some(id) = &r.native_id {
            id.clone()
        } else {
            while used.contains(&next.to_string()) {
                next += 1;
            }
            let id = next.to_string();
            used.insert(id.clone());
            id
        };
        out.insert(r.id, id);
    }
    out
}
pub(super) fn patch_runs(d: &Document, p: &scrupulous_studio_doc::Paragraph, n: &mut Node) {
    if d.revisions.is_empty() {
        return;
    }
    let ids = native_ids(d);
    let mut children = Vec::new();
    let mut offset = 0;
    for child in std::mem::take(&mut n.children) {
        let Child::Element(mut run) = child else {
            children.push(child);
            continue;
        };
        if run.name != "Text" {
            children.push(Child::Element(run));
            continue;
        }
        let value = run.text();
        let chars: Vec<_> = value.chars().collect();
        let mut boundaries = vec![0, chars.len()];
        for r in &p.revision_ranges {
            for b in [r.start, r.end] {
                if b > offset && b < offset + chars.len() {
                    boundaries.push(b - offset);
                }
            }
        }
        boundaries.sort_unstable();
        boundaries.dedup();
        run.remove("RevisionID");
        for pair in boundaries.windows(2) {
            let mut part = run.clone();
            part.children = vec![Child::Text(chars[pair[0]..pair[1]].iter().collect())];
            if let Some(revision) = p
                .revision_ranges
                .iter()
                .find(|r| r.start <= offset + pair[0] && r.end > offset + pair[0])
                .map(|r| r.revision)
                .or(p.revision)
                && let Some(id) = ids.get(&revision)
            {
                part.set("RevisionID", id);
            }
            children.push(Child::Element(part));
        }
        if chars.is_empty() {
            children.push(Child::Element(run));
        }
        offset += chars.len();
    }
    n.children = children;
}
pub(super) fn write(
    d: &Document,
    root: &mut Node,
    original_locations: &Locations<'_>,
    locations: &Locations<'_>,
    synthesize_revision_header: bool,
) {
    let ids = native_ids(d);
    if !d.revisions.is_empty() || root.child("Revisions").is_some() {
        let mut table = root
            .child("Revisions")
            .cloned()
            .unwrap_or_else(|| Node::new("Revisions"));
        table.set(
            "ActiveSet",
            d.active_revision
                .and_then(|id| ids.get(&id).cloned())
                .unwrap_or_else(|| "0".into()),
        );
        table.set("RevisionMode", yes(d.revision_settings.enabled));
        table.set("Location", d.revision_settings.mark_location.to_string());
        table.set("ShowPageColor", yes(d.revision_settings.show_page_colors));
        table.set(
            "RevisionsShown",
            match d.revision_settings.display {
                RevisionDisplay::Active => "Active",
                RevisionDisplay::All => "All",
                RevisionDisplay::Collated => "Collated",
                RevisionDisplay::SinceFullDraft => "LastFull",
                RevisionDisplay::None => "None",
            },
        );
        let original: Vec<_> = table
            .elements()
            .filter(|n| n.name == "Revision")
            .cloned()
            .collect();
        table
            .children
            .retain(|c| !matches!(c,Child::Element(n) if n.name=="Revision"));
        for r in &d.revisions {
            let mut n = original
                .iter()
                .find(|n| n.attr("ID") == ids.get(&r.id).map(String::as_str))
                .cloned()
                .unwrap_or_else(|| Node::new("Revision"));
            n.set("ID", &ids[&r.id]);
            n.set("Name", r.label());
            n.set("Mark", &r.mark);
            n.set("FullRevision", yes(r.full_draft));
            n.set("Style", style_name(&r.style));
            encode_color(&mut n, "Color", r.text_color.unwrap_or(Color(0, 0, 0)));
            encode_color(&mut n, "PageColor", r.color);
            table.children.push(Child::Element(n));
        }
        root.put(table);
    }
    let mut deleted = root
        .child("DeletedText")
        .cloned()
        .unwrap_or_else(|| Node::new("DeletedText"));
    let mut original_deletions = BTreeMap::<_, VecDeque<_>>::new();
    if let Some(table) = root.child("DeletedText") {
        let new_index = index(locations);
        for node in table.elements().filter(|n| n.name == "DeletedTextLocation") {
            if let Some(original_offset) = node.attr("Offset").and_then(|value| value.parse().ok())
                && let Some(revision) = node.attr("RevisionID")
                && let Some(offset) = remap(original_locations, &new_index, original_offset)
            {
                original_deletions
                    .entry((offset, revision))
                    .or_default()
                    .push_back(node);
            }
        }
    }
    deleted.children.retain(
        |child| !matches!(child, Child::Element(node) if node.name == "DeletedTextLocation"),
    );
    for p in &d.paragraphs {
        for m in &p.deletion_marks {
            if let Some(id) = ids.get(&m.revision) {
                let offset = position(d, locations, p.id, m.offset);
                let mut n = original_deletions
                    .get_mut(&(offset, id.as_str()))
                    .and_then(VecDeque::pop_front)
                    .cloned()
                    .unwrap_or_else(|| Node::new("DeletedTextLocation"));
                n.set("Offset", offset.to_string());
                n.set("RevisionID", id);
                deleted.children.push(Child::Element(n));
            }
        }
    }
    if deleted.attrs.is_empty()
        && deleted
            .children
            .iter()
            .all(|child| matches!(child, Child::Text(text) if text.trim().is_empty()))
    {
        root.children
            .retain(|child| !matches!(child, Child::Element(node) if node.name == "DeletedText"));
    } else {
        root.put(deleted);
    }
    let mut locks = root
        .child("LockedPages")
        .cloned()
        .unwrap_or_else(|| Node::new("LockedPages"));
    let original_locks: BTreeMap<_, _> = root
        .child("LockedPages")
        .into_iter()
        .flat_map(Node::elements)
        .filter(|node| node.name == "LockedPage")
        .enumerate()
        .map(|(i, node)| (node.attr("PageNumber").unwrap_or("1"), (i, node)))
        .collect();
    locks
        .children
        .retain(|child| !matches!(child, Child::Element(node) if node.name == "LockedPage"));
    for (i, p) in d.locked_pages.iter().enumerate() {
        let original = original_locks.get(p.label.as_str());
        let mut n = original
            .map(|(_, node)| (*node).clone())
            .unwrap_or_else(|| Node::new("LockedPage"));
        if n.attr("Deleted").is_none() {
            n.set("Deleted", "0");
        }
        if original.is_none_or(|(old, _)| {
            *old != i
                || n.attr("LevelIndex").is_none()
                || n.attr("LockLevel").and_then(|level| level.parse().ok()) != Some(p.level)
        }) {
            n.set("LevelIndex", i.to_string());
        }
        n.set("LockLevel", p.level.to_string());
        n.set("PageNumber", &p.label);
        n.set(
            "Position",
            position(d, locations, p.paragraph, p.offset).to_string(),
        );
        locks.children.push(Child::Element(n));
    }
    root.put(locks);
    let mut n = root
        .child("SceneNumberOptions")
        .cloned()
        .unwrap_or_else(|| Node::new("SceneNumberOptions"));
    n.set(
        "NumberScheme",
        if d.scene_number_settings.scheme == NumberScheme::Prefix {
            "A2"
        } else {
            "1A"
        },
    );
    n.set(
        "ShowNumbersOnLeft",
        yes(d.show_scene_numbers && d.scene_number_settings.show_left),
    );
    n.set(
        "ShowNumbersOnRight",
        yes(d.show_scene_numbers && d.scene_number_settings.show_right),
    );
    n.set("LeftLocation", d.scene_number_settings.left.to_string());
    n.set("RightLocation", d.scene_number_settings.right.to_string());
    let mut font = n
        .child("FontSpec")
        .cloned()
        .unwrap_or_else(|| Node::new("FontSpec"));
    if font.attr("Font").is_none() {
        font.set("Font", "Courier Prime");
    }
    if font.attr("Size").is_none() {
        font.set("Size", "12");
    }
    n.put(font);
    root.put(n);
    let has_revision_markup = d.paragraphs.iter().any(|paragraph| {
        paragraph.revision.is_some()
            || !paragraph.revision_ranges.is_empty()
            || !paragraph.deletion_marks.is_empty()
    });
    let show_revision_header = !d.revisions.is_empty()
        && d.revision_settings.display != RevisionDisplay::None
        && (d.revision_settings.enabled || has_revision_markup);
    if synthesize_revision_header && show_revision_header {
        let mut headers = root
            .child("HeaderAndFooter")
            .cloned()
            .unwrap_or_else(|| Node::new("HeaderAndFooter"));
        headers.set("HeaderVisible", "Yes");
        headers.set("HeaderFirstPage", "Yes");
        let mut header = headers
            .child("Header")
            .cloned()
            .unwrap_or_else(|| Node::new("Header"));
        fn has_label(n: &Node) -> bool {
            n.name == "DynamicLabel"
                && matches!(
                    n.attr("Type"),
                    Some("Collated Revisions" | "Active Revision")
                )
                || n.elements().any(has_label)
        }
        if !has_label(&header) {
            let mut paragraph = Node::new("Paragraph");
            paragraph.set("Type", "Action");
            paragraph.set("Alignment", "Left");
            let mut field = Node::new("DynamicLabel");
            field.set("Type", "Collated Revisions");
            field.set("Font", "Courier Prime");
            field.set("Size", "12");
            field.set("Color", encoded_color(Color(0, 0, 0)));
            paragraph.children.push(Child::Element(field));
            header.children.insert(0, Child::Element(paragraph));
        }
        if root.child("HeaderAndFooter").is_none() {
            let mut paragraph = Node::new("Paragraph");
            paragraph.set("Type", "Action");
            paragraph.set("Alignment", "Right");
            let mut field = Node::new("DynamicLabel");
            field.set("Type", "Page #");
            field.set("Font", "Courier Prime");
            field.set("Size", "12");
            paragraph.children.push(Child::Element(field));
            header.children.push(Child::Element(paragraph));
        }
        headers.put(header);
        root.put(headers);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use scrupulous_studio_doc::Element;
    fn native_only(xml: &str) -> String {
        let mut root = super::super::xml::parse(xml).unwrap();
        root.children
            .retain(|c| !matches!(c,Child::Element(n) if n.name=="ScriptCraftData"));
        fn strip(n: &mut Node) {
            n.attrs.retain(|(k, _)| !k.starts_with("ScriptCraft"));
            for child in n.elements_mut() {
                strip(child);
            }
        }
        strip(&mut root);
        let mut out = String::new();
        root.serialize(&mut out);
        out
    }
    #[test]
    fn fdx_production_fixture_loads_deleted_positions_page_locks_and_stored_omitted_scenes() {
        let source =
            include_str!("../../../../../../../ScrupulousSandbox/fixtures/production-native.fdx");
        let d = super::super::read(source).unwrap();
        assert_eq!(d.paragraphs.len(), 60);
        assert_eq!(d.revisions.len(), 4);
        assert!(d.revision_settings.enabled);
        assert_eq!(d.locked_pages.len(), 5);
        assert_eq!(d.paragraphs[1].revision_ranges[0].start, 17);
        assert_eq!(d.paragraphs[2].deletion_marks[0].offset, 24);
        assert!(d.paragraphs[15].omitted);
        assert_eq!(d.paragraphs[15].text, "INT. REVISION LAB 2 - DAY");
        let rewritten = super::super::write(&d).unwrap();
        let reopened = super::super::read(&native_only(&rewritten)).unwrap();
        assert_eq!(reopened.paragraphs.len(), 60);
        assert!(reopened.paragraphs[15].omitted);
        assert_eq!(reopened.paragraphs[16].text, d.paragraphs[16].text);
        assert_eq!(reopened.paragraphs[2].deletion_marks[0].offset, 24);
        assert_eq!(reopened.locked_pages.len(), 5);
        assert!(rewritten.contains("<OmittedScene>"));
        assert!(rewritten.contains("Font=\"Courier Prime\""));
    }

    #[test]
    fn final_draft_13_omission_preserves_distinct_visible_and_stored_scene_data() {
        let source = r#"<FinalDraft DocumentType="Script" Version="6"><Content>
          <Paragraph Type="Scene Heading" id="2fea10cd-22d4-4119-9be0-0e79c647bf45" OutlineLevel="2">
            <SceneProperties Number="7" Page="4" Length="0" Locked="Yes" Title="Production slate">
              <SceneArcBeats><CharacterArcBeat Name="CASEY">
                <Paragraph id="b1402502-7133-45a9-a125-86153f1a232e" OutlineLevel="0"/>
              </CharacterArcBeat></SceneArcBeats>
            </SceneProperties>
            <Text Font="Courier Final Draft" RevisionID="1" Style="Italic">OMIS😀</Text>
            <OmittedScene CustomAttr="body">
              <Paragraph Type="Scene Heading" id="f4361623-98c5-4bcd-9d89-fec5bdd113d5">
                <SceneProperties Page="9" Length="1/8" Title="Original scene"/>
                <Text>INT. LAB - DAY</Text>
              </Paragraph>
              <CustomData Value="keep this between paragraphs"/>
              <Paragraph Type="Action"><Text>One beat.</Text></Paragraph>
            </OmittedScene>
          </Paragraph>
          <Paragraph Type="Scene Heading"><Text>EXT. BRIDGE - DAY</Text></Paragraph>
        </Content><Revisions><Revision ID="1" Name="Red"/></Revisions>
        <LockedPages><LockedPage PageNumber="3" Position="7"/></LockedPages>
        <DeletedText><DeletedTextLocation Offset="8" RevisionID="1"/></DeletedText>
        </FinalDraft>"#;
        let mut document = super::super::read(source).unwrap();
        let [heading, _, next] = document.paragraphs.as_mut_slice() else {
            panic!("expected three screenplay paragraphs");
        };
        assert!(heading.omitted);
        assert_eq!(heading.scene_number.as_deref(), Some("7"));
        assert_eq!(heading.synopsis, "Original scene");
        assert_eq!(document.locked_pages[0].paragraph, next.id);
        assert_eq!(next.deletion_marks[0].offset, 1);
        heading.scene_number = Some("8A".into());
        let heading_id = heading.id;
        document
            .edit_text(heading_id, "INT. LAB - NIGHT".into())
            .unwrap();

        let saved = super::super::write_native_with_report(&document)
            .unwrap()
            .xml;
        let root = super::super::xml::parse(&saved).unwrap();
        let outer = root.child("Content").unwrap().child("Paragraph").unwrap();
        assert_eq!(
            outer.attr("id"),
            Some("2fea10cd-22d4-4119-9be0-0e79c647bf45")
        );
        assert_eq!(outer.attr("OutlineLevel"), Some("2"));
        assert_eq!(outer.child("Text").unwrap().attr("Style"), Some("Italic"));
        assert_eq!(outer.child("Text").unwrap().attr("RevisionID"), Some("1"));
        assert_eq!(outer.child("Text").unwrap().text(), "OMIS😀");
        let properties = outer.child("SceneProperties").unwrap();
        assert_eq!(properties.attr("Number"), Some("8A"));
        assert_eq!(properties.attr("Title"), Some("Production slate"));
        assert_eq!(
            properties
                .child("SceneArcBeats")
                .unwrap()
                .child("CharacterArcBeat")
                .unwrap()
                .child("Paragraph")
                .unwrap()
                .attr("id"),
            Some("b1402502-7133-45a9-a125-86153f1a232e")
        );
        let scene = outer.child("OmittedScene").unwrap();
        assert_eq!(scene.attr("CustomAttr"), Some("body"));
        let order: Vec<_> = scene.elements().map(|node| node.name.as_str()).collect();
        assert_eq!(order, ["Paragraph", "CustomData", "Paragraph"]);
        let inner = scene.child("Paragraph").unwrap();
        assert_eq!(
            inner.attr("id"),
            Some("f4361623-98c5-4bcd-9d89-fec5bdd113d5")
        );
        assert_eq!(super::super::text(inner), "INT. LAB - NIGHT");
        assert!(!saved.contains("ScriptCraftOmitted"));
        let reopened = super::super::read(&saved).unwrap();
        assert_eq!(reopened.paragraphs[0].scene_number.as_deref(), Some("8A"));
        assert_eq!(
            reopened.locked_pages[0].paragraph,
            reopened.paragraphs[2].id
        );
        assert_eq!(reopened.paragraphs[2].deletion_marks[0].offset, 1);
        assert_eq!(
            reopened.paragraphs[0].revision_ranges,
            document.paragraphs[0].revision_ranges
        );
    }

    #[test]
    fn final_draft_13_native_annotation_metadata_follows_shifted_utf16_positions() {
        let source = r#"<FinalDraft DocumentType="Script" Version="6"><Content>
          <Paragraph Type="Action"><Text>A😀B</Text></Paragraph>
          <Paragraph Type="Action"><Text>SECOND</Text></Paragraph>
        </Content><Revisions><Revision ID="1" Name="Red"/></Revisions>
        <LockedPages>
          <LockedPage PageNumber="A" Position="2"/>
          <LockedPage PageNumber="2" LockLevel="1" LevelIndex="9" Position="5"
            id="de86cc49-832a-46cd-bd93-eddb5ede448e"/>
        </LockedPages>
        <DeletedText>
          <DeletedTextLocation Offset="7" RevisionID="1" id="ce5bacec-c224-4667-b780-7e8d8ebe8602"/>
          <DeletedTextLocation Offset="12" RevisionID="1" id="invalid"/>
        </DeletedText>
        </FinalDraft>"#;
        let mut document = super::super::read(source).unwrap();
        assert_eq!(document.locked_pages.len(), 1);
        assert_eq!(document.paragraphs[1].deletion_marks.len(), 1);
        let first = document.paragraphs[0].id;
        super::super::preserve_text_edits(
            &mut document,
            &[super::super::TextEdit {
                paragraph: first,
                start: 1,
                end: 1,
                replacement: "😀".into(),
            }],
        )
        .unwrap();
        document.edit_text(first, "A😀😀B".into()).unwrap();
        let saved = super::super::write_native_with_report(&document)
            .unwrap()
            .xml;
        let root = super::super::xml::parse(&saved).unwrap();
        let locked = root
            .child("LockedPages")
            .unwrap()
            .child("LockedPage")
            .unwrap();
        assert_eq!(locked.attr("Position"), Some("7"));
        assert_eq!(locked.attr("LevelIndex"), Some("9"));
        assert_eq!(
            locked.attr("id"),
            Some("de86cc49-832a-46cd-bd93-eddb5ede448e")
        );
        let deleted = root
            .child("DeletedText")
            .unwrap()
            .child("DeletedTextLocation")
            .unwrap();
        assert_eq!(deleted.attr("Offset"), Some("9"));
        assert_eq!(
            deleted.attr("id"),
            Some("ce5bacec-c224-4667-b780-7e8d8ebe8602")
        );
        let reopened = super::super::read(&saved).unwrap();
        assert_eq!(
            reopened.locked_pages[0].paragraph,
            reopened.paragraphs[1].id
        );
        assert_eq!(reopened.paragraphs[1].deletion_marks[0].offset, 2);
        assert_eq!(reopened.paragraphs[1].deletion_marks.len(), 1);
        assert!(!saved.contains(r#"id="invalid""#));
    }
    #[test]
    fn unicode_native_positions_count_utf16_and_round_trip_without_private_metadata() {
        let mut d = Document {
            paragraphs: vec![
                scrupulous_studio_doc::Paragraph::new(1, Element::Action, "a😀bc"),
                scrupulous_studio_doc::Paragraph::new(2, Element::Action, "second"),
            ],
            next_id: 3,
            ..Default::default()
        };
        d.standard_revision_sets().unwrap();
        let blue = d.revisions[1].id;
        d.active_revision = Some(blue);
        d.revision_settings.enabled = true;
        d.paragraphs[0].mark_range(2, 3, Some(blue));
        d.paragraphs[1].deletion_marks.push(DeletionMark {
            offset: 2,
            revision: blue,
        });
        d.locked_pages.push(LockedPage {
            paragraph: 2,
            offset: 0,
            label: "2A".into(),
            level: 1,
        });
        let xml = super::super::write(&d).unwrap();
        assert!(xml.contains("Position=\"6\""));
        assert!(xml.contains("Offset=\"8\""));
        let reopened = super::super::read(&native_only(&xml)).unwrap();
        assert_eq!(reopened.paragraphs[0].revision_ranges[0].start, 2);
        assert_eq!(reopened.paragraphs[1].deletion_marks[0].offset, 2);
        assert_eq!(reopened.locked_pages[0].offset, 0);
    }
    #[test]
    fn full_draft_and_revision_filters_use_native_attributes() {
        let mut d = Document::default();
        d.standard_revision_sets().unwrap();
        d.revisions[1].full_draft = true;
        d.revisions[1].date = "2026-10-14".into();
        d.active_revision = Some(d.revisions[1].id);
        d.revision_settings.display = RevisionDisplay::SinceFullDraft;
        let xml = super::super::write(&d).unwrap();
        assert!(xml.contains("RevisionsShown=\"LastFull\""));
        let reopened = super::super::read(&native_only(&xml)).unwrap();
        assert!(reopened.revisions[1].full_draft);
        assert_eq!(reopened.revisions[1].label(), "Blue - 2026-10-14");
        assert_eq!(
            reopened.revision_settings.display,
            RevisionDisplay::SinceFullDraft
        );
    }
}
