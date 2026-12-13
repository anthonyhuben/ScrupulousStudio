//! Final Draft interchange without Scrupulous extensions.
use super::{Child, Node};
use scrupulous_studio_doc::{Document, Element, Id, character_name};
use std::collections::BTreeMap;

pub(super) fn normalize_automatic_continueds(
    document: &Document,
    root: &Node,
    originals: &BTreeMap<Id, (&Node, bool)>,
) -> Option<Document> {
    let settings = &document.more_continues;
    let suffix = normalized_suffix(&settings.dialogue_continued_text);
    if !settings.automatic_character_continued
        || !matches!(suffix.as_str(), "(CONT'D)" | "(CONTINUED)")
        || document.revision_settings.enabled
        || has_unmapped_positions(root)
    {
        return None;
    }

    let mut speaker = None;
    let mut last_spoken = None;
    let mut interrupted = false;
    let mut omitted = false;
    let mut edits = Vec::new();
    for (index, paragraph) in document.paragraphs.iter().enumerate() {
        let kind = document.element_format_ref(paragraph).paginate_as;
        if paragraph.kind == Element::SceneHeading {
            omitted = paragraph.omitted;
        }
        if omitted || paragraph.kind == Element::SceneHeading {
            speaker = None;
            last_spoken = None;
            interrupted = false;
            continue;
        }
        match kind {
            Element::Character if paragraph.kind == Element::Character => {
                let dual = paragraph.dual
                    || document.paragraphs[index + 1..]
                        .iter()
                        .find(|next| {
                            !matches!(next.kind, Element::Dialogue | Element::Parenthetical)
                        })
                        .is_some_and(|next| next.kind == Element::Character && next.dual);
                let name = character_name(&paragraph.text);
                if dual || name.is_empty() {
                    speaker = None;
                    last_spoken = None;
                } else {
                    if interrupted
                        && last_spoken.as_ref() == Some(&name)
                        && let Some((cue, tail)) = paragraph.text.rsplit_once(" (")
                        && normalized_suffix(&format!("({tail}")) == suffix
                        && paragraph.style_ranges.is_empty()
                        && paragraph.revision.is_none()
                        && paragraph.revision_ranges.is_empty()
                        && paragraph.deletion_marks.is_empty()
                        && !document
                            .locked_pages
                            .iter()
                            .any(|page| page.paragraph == paragraph.id)
                        && !document
                            .tags
                            .iter()
                            .any(|tag| tag.paragraph == paragraph.id)
                        && !document
                            .notes
                            .iter()
                            .any(|note| note.paragraph == paragraph.id)
                        && originals
                            .get(&paragraph.id)
                            .is_none_or(|(node, _)| plain_cue(node))
                    {
                        edits.push((index, cue.trim_end().to_owned()));
                    }
                    speaker = Some(name);
                }
                interrupted = false;
            }
            Element::Dialogue if !paragraph.text.trim().is_empty() => {
                last_spoken.clone_from(&speaker);
            }
            Element::Parenthetical | Element::Dialogue => {}
            Element::Action => {
                speaker = None;
                interrupted |= !paragraph.text.trim().is_empty();
            }
            _ => {
                speaker = None;
                last_spoken = None;
                interrupted = false;
            }
        }
    }
    if edits.is_empty() {
        return None;
    }
    let mut document = document.clone();
    for (index, cue) in edits {
        document.paragraphs[index].text = cue;
    }
    Some(document)
}

fn normalized_suffix(value: &str) -> String {
    value.trim().replace(['’', '‘'], "'").to_ascii_uppercase()
}

fn plain_cue(node: &Node) -> bool {
    node.attrs
        .iter()
        .all(|(key, _)| matches!(key.as_str(), "Type" | "ScriptCraftId"))
        && node.elements().all(|run| {
            run.name == "Text"
                && run
                    .attrs
                    .iter()
                    .all(|(key, _)| matches!(key.as_str(), "Style" | "Font" | "Size"))
                && run.elements().next().is_none()
        })
}

fn has_unmapped_positions(root: &Node) -> bool {
    // These sections can contain foreign text anchors that the FDX editor does not rebase.
    [
        "AltCollection",
        "Images",
        "ListItems",
        "WriterMarkup",
        "Outlines",
    ]
    .iter()
    .any(|name| {
        root.child(name)
            .is_some_and(|section| section.elements().next().is_some())
    }) || root
        .child("SpellCheckIgnoreLists")
        .and_then(|section| section.child("IgnoredRanges"))
        .is_some_and(|ranges| {
            !ranges.attrs.is_empty()
                || ranges.elements().next().is_some()
                || !ranges.text().trim().is_empty()
        })
        || root
            .child("TextState")
            .and_then(|state| state.attr("Selection"))
            .is_some_and(|selection| selection != "0,0")
}

pub(super) fn finish_export(root: &mut Node) {
    if let Some(settings) = root
        .elements_mut()
        .find(|node| node.name == "ElementSettings" && node.attr("Type") == Some("Transition"))
        && let Some(spec) = settings
            .elements_mut()
            .find(|node| node.name == "ParagraphSpec")
        && spec.attr("Alignment") == Some("Right")
        && spec.attr("LeftIndent") == Some("5.50")
        && spec.attr("RightIndent") == Some("7.097")
    {
        // Final Draft writes its standard transition stop to hundredths of an inch.
        spec.set("RightIndent", "7.10");
    }
    if let Some(revisions) = root.child("Revisions")
        && revisions.child("Revision").is_none()
        && revisions.attr("RevisionMode") != Some("Yes")
    {
        // Final Draft creates an inactive Red set in a new script. Preserve any
        // actual set table and its active selection.
        let mut revisions = revisions.clone();
        let mut red = Node::new("Revision");
        for (name, value) in [
            ("Color", "#EBEB62627B7B"),
            ("FullRevision", "No"),
            ("ID", "1"),
            ("Mark", "*"),
            ("Name", "Red"),
            ("PageColor", "#FFFFFFFFFFFF"),
            ("Style", ""),
        ] {
            red.set(name, value);
        }
        revisions.set("ActiveSet", "1");
        revisions.put(red);
        root.put(revisions);
    }
    strip_extensions(root);
}

fn private(name: &str) -> bool {
    name.starts_with("ScriptCraft") || name.starts_with("Scrupulous-Studio")
}

fn strip_extensions(node: &mut Node) {
    node.attrs.retain(|(name, _)| !private(name));
    node.children
        .retain(|child| !matches!(child, Child::Element(child) if private(&child.name)));
    for child in node.elements_mut() {
        strip_extensions(child);
    }
}
