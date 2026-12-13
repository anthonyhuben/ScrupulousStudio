use super::{Node, attr, color_hex, flag, parse_hex_color, put_attr, styles};
use crate::{Result, xml_escape};
use scrupulous_studio_doc::{
    Color, DeletionMark, Document, Id, Paragraph, Revision, RevisionDisplay, RevisionRange,
    TextStyle,
};
use std::collections::BTreeMap;
use std::fmt::Write as _;

const COLORS: [(&str, Color); 10] = [
    ("White", Color(255, 255, 255)),
    ("Blue", Color(198, 237, 254)),
    ("Pink", Color(253, 204, 212)),
    ("Yellow", Color(253, 255, 171)),
    ("Green", Color(209, 254, 208)),
    ("Goldenrod", Color(250, 205, 57)),
    ("Buff", Color(252, 237, 157)),
    ("Salmon", Color(248, 174, 142)),
    ("Cherry", Color(251, 164, 180)),
    ("Tan", Color(219, 196, 155)),
];

pub(super) fn read_sets(root: &Node, doc: &mut Document) -> Result<BTreeMap<i32, Id>> {
    let mut ids = BTreeMap::new();
    if let Some(sets) = root
        .child("lists")
        .and_then(|lists| lists.child("revision_colors"))
    {
        for set in sets.elements().filter(|n| n.name == "revision_color") {
            let Some(index) = index(Some(set), "index") else {
                continue;
            };
            if ids.contains_key(&index) || doc.revisions.len() >= 1000 {
                continue;
            }
            let fallback = color_for_index(
                set.attr("color_index")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(index),
            );
            let id = doc.allocate_id()?;
            let name = set
                .attr("name")
                .filter(|s| !s.trim().is_empty() && s.len() <= 512);
            doc.revisions.push(Revision {
                id,
                name: name.unwrap_or(fallback.0).into(),
                color: set
                    .attr("color")
                    .and_then(parse_hex_color)
                    .unwrap_or(fallback.1),
                style: styles::emphasis(Some(set), TextStyle::default()),
                text_color: set.attr("text_color").and_then(parse_hex_color),
                mark: set
                    .attr("mark")
                    .unwrap_or("*")
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(2)
                    .collect(),
                native_id: Some(index.to_string()),
                ..Revision::default()
            });
            ids.insert(index, id);
        }
    }
    let settings = root.child("settings");
    doc.active_revision = index(settings, "revision").and_then(|index| ids.get(&index).copied());
    doc.revision_settings.enabled =
        flag(settings, "revision_mode").unwrap_or(false) && doc.active_revision.is_some();
    doc.revision_settings.display = match attr(settings, "show_revisions") {
        Some("none" | "false" | "0") => RevisionDisplay::None,
        Some("all") => RevisionDisplay::All,
        Some("true" | "1") if flag(settings, "show_all_revisions") == Some(true) => {
            RevisionDisplay::All
        }
        _ => RevisionDisplay::Active,
    };
    Ok(ids)
}

fn color_for_index(index: i32) -> (&'static str, Color) {
    usize::try_from(index)
        .ok()
        .and_then(|index| COLORS.get(index))
        .copied()
        .unwrap_or(COLORS[0])
}

fn index(node: Option<&Node>, key: &str) -> Option<i32> {
    attr(node, key)?.parse::<i32>().ok().filter(|v| *v >= 0)
}

fn ensure_set(index: i32, ids: &mut BTreeMap<i32, Id>, doc: &mut Document) -> Result<Option<Id>> {
    if let Some(id) = ids.get(&index) {
        return Ok(Some(*id));
    }
    if doc.revisions.len() >= 1000 {
        return Ok(None);
    }
    let id = doc.allocate_id()?;
    let (name, color) = color_for_index(index);
    doc.revisions.push(Revision {
        id,
        name: if index < COLORS.len() as i32 {
            name.into()
        } else {
            format!("Revision {index}")
        },
        color,
        native_id: Some(index.to_string()),
        ..Revision::default()
    });
    ids.insert(index, id);
    Ok(Some(id))
}

pub(super) fn run_index(run: &Node) -> Option<i32> {
    index(Some(run), "revision")
}

pub(super) fn read_annotations(
    paragraph: &mut Paragraph,
    node: &Node,
    runs: &[(usize, usize, i32)],
    ids: &mut BTreeMap<i32, Id>,
    doc: &mut Document,
) -> Result<()> {
    for &(start, end, index) in runs {
        let Some(revision) = ensure_set(index, ids, doc)? else {
            continue;
        };
        if let Some(last) = paragraph.revision_ranges.last_mut()
            && last.end == start
            && last.revision == revision
        {
            last.end = end;
        } else {
            paragraph.revision_ranges.push(RevisionRange {
                start,
                end,
                revision,
            });
        }
    }
    let len = paragraph.text.chars().count();
    if let [range] = paragraph.revision_ranges.as_slice()
        && range.start == 0
        && range.end == len
    {
        paragraph.revision = Some(range.revision);
        paragraph.revision_ranges.clear();
    }
    if let Some(marks) = node.child("marks") {
        // OSF offsets count UTF-16 code units. Scrupulous counts Unicode scalar values.
        let mut offsets = BTreeMap::new();
        let mut units = 0;
        for (offset, c) in paragraph.text.chars().enumerate() {
            offsets.insert(units, offset);
            units += c.len_utf16();
        }
        offsets.insert(units, len);
        for mark in marks.elements().filter(|n| n.name == "mark") {
            let Some(at) = mark.attr("at").and_then(|s| s.parse().ok()) else {
                continue;
            };
            let Some(&offset) = offsets.get(&at) else {
                continue;
            };
            let Some(index) = index(Some(mark), "revision") else {
                continue;
            };
            if let Some(revision) = ensure_set(index, ids, doc)? {
                paragraph
                    .deletion_marks
                    .push(DeletionMark { offset, revision });
            }
        }
    }
    Ok(())
}

pub(super) fn export_indices(doc: &Document) -> BTreeMap<Id, usize> {
    let mut ids = BTreeMap::new();
    let mut taken = std::collections::BTreeSet::new();
    for set in &doc.revisions {
        if let Some(index) = set
            .native_id
            .as_deref()
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|v| *v <= i32::MAX as usize)
            && taken.insert(index)
        {
            ids.insert(set.id, index);
        }
    }
    let mut available = (0..).filter(|index| !taken.contains(index));
    for set in &doc.revisions {
        ids.entry(set.id)
            .or_insert_with(|| available.next().unwrap_or_default());
    }
    ids
}

pub(super) fn write_sets(out: &mut String, doc: &Document, ids: &BTreeMap<Id, usize>) {
    out.push_str("    <revision_colors>\n");
    if ids.is_empty() {
        for (index, (name, _)) in COLORS.iter().enumerate() {
            let mark = if index == 0 { "" } else { "*" };
            let _ = writeln!(
                out,
                "      <revision_color name=\"{name}\" index=\"{index}\" color_name=\"{name}\" color_index=\"{index}\" mark=\"{mark}\"/>"
            );
        }
    }
    for set in &doc.revisions {
        let index = ids[&set.id];
        let closest = COLORS.iter().enumerate().min_by_key(|(_, (_, c))| {
            let squared = |a: u8, b: u8| (i32::from(a) - i32::from(b)).pow(2);
            squared(c.0, set.color.0) + squared(c.1, set.color.1) + squared(c.2, set.color.2)
        });
        let (color_index, (color_name, _)) = closest.unwrap_or((0, &COLORS[0]));
        out.push_str("      <revision_color");
        put_attr(out, "index", &index.to_string());
        put_attr(out, "name", &set.label());
        put_attr(out, "color_name", color_name);
        put_attr(out, "color_index", &color_index.to_string());
        put_attr(out, "color", &color_hex(set.color));
        put_attr(out, "mark", &set.mark);
        if let Some(color) = set.text_color {
            put_attr(out, "text_color", &color_hex(color));
        }
        super::write_emphasis(out, set.style, false);
        out.push_str("/>\n");
    }
    out.push_str("    </revision_colors>\n");
}

pub(super) fn write_runs(
    out: &mut String,
    paragraph: &Paragraph,
    text: &str,
    removed_prefix: usize,
    style: TextStyle,
    explicit_style: bool,
    ids: &BTreeMap<Id, usize>,
) {
    let mut start = 0;
    let style_at = |offset| {
        scrupulous_studio_doc::TextStyleRange::at(&paragraph.style_ranges, offset).unwrap_or(style)
    };
    let mut run_style = style_at(removed_prefix);
    let mut revision = ids.get(&paragraph.revision_for_offset(removed_prefix).unwrap_or(0));
    for (offset, (byte, _)) in text.char_indices().enumerate() {
        let next_style = style_at(offset + removed_prefix);
        let next = paragraph
            .revision_for_offset(offset + removed_prefix)
            .and_then(|id| ids.get(&id));
        if next != revision || next_style != run_style {
            write_run(
                out,
                &text[start..byte],
                run_style,
                explicit_style || run_style != style,
                revision.copied(),
            );
            start = byte;
            revision = next;
            run_style = next_style;
        }
    }
    write_run(
        out,
        &text[start..],
        run_style,
        explicit_style || run_style != style,
        revision.copied(),
    );

    if !paragraph.deletion_marks.is_empty() {
        let mut units = 0;
        let mut offsets: Vec<_> = text
            .chars()
            .map(|c| {
                let offset = units;
                units += c.len_utf16();
                offset
            })
            .collect();
        offsets.push(units);
        out.push_str("      <marks>\n");
        for mark in &paragraph.deletion_marks {
            if let Some(index) = ids.get(&mark.revision) {
                let offset = mark
                    .offset
                    .saturating_sub(removed_prefix)
                    .min(offsets.len() - 1);
                let _ = writeln!(
                    out,
                    "        <mark at=\"{}\" revision=\"{index}\"/>",
                    offsets[offset]
                );
            }
        }
        out.push_str("      </marks>\n");
    }
}

pub(super) fn write_run(
    out: &mut String,
    text: &str,
    style: TextStyle,
    explicit_style: bool,
    revision: Option<usize>,
) {
    out.push_str("      <text");
    super::write_emphasis(out, style, explicit_style);
    if let Some(index) = revision {
        put_attr(out, "revision", &index.to_string());
    }
    if text.is_empty() {
        out.push_str("/>\n");
    } else {
        let _ = writeln!(out, ">{}</text>", xml_escape(text));
    }
}
