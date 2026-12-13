//! Native FDX production tags link text runs to occurrences, definitions and categories.
use super::{Child, FdxIssue, Node, Result, issue, text};
use scrupulous_studio_doc::{Document, Id, Tag};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Label<'a> {
    category: &'a str,
    item: &'a str,
}

impl<'a> From<&'a Tag> for Label<'a> {
    fn from(tag: &'a Tag) -> Self {
        Self {
            category: &tag.category,
            item: &tag.item,
        }
    }
}

fn entries<'a>(
    data: Option<&'a Node>,
    container: &str,
    name: &'a str,
) -> impl Iterator<Item = &'a Node> {
    data.and_then(|data| data.child(container))
        .into_iter()
        .flat_map(Node::elements)
        .filter(move |node| node.name == name)
}

fn native_id(node: &Node) -> Option<&str> {
    node.attr("Id").or_else(|| node.attr("ID"))
}

fn definitions(data: Option<&Node>) -> BTreeMap<&str, Label<'_>> {
    let categories: BTreeMap<_, _> = entries(data, "TagCategories", "TagCategory")
        .filter_map(|node| Some((native_id(node)?, node.attr("Name")?)))
        .collect();
    entries(data, "TagDefinitions", "TagDefinition")
        .filter_map(|node| {
            let category = *categories.get(node.attr("CatId").or_else(|| node.attr("CatID"))?)?;
            let item = node.attr("Label")?;
            if category.trim().is_empty() || item.trim().is_empty() {
                return None;
            }
            Some((native_id(node)?, Label { category, item }))
        })
        .collect()
}

fn occurrences(data: Option<&Node>) -> BTreeMap<&str, Vec<String>> {
    entries(data, "Tags", "Tag")
        .filter_map(|node| {
            let ids = node
                .elements()
                .filter(|child| child.name == "DefId")
                .map(|child| child.text().trim().to_owned())
                .collect();
            Some((node.attr("Number")?, ids))
        })
        .collect()
}

pub(super) fn read(
    root: &Node,
    nodes: &[(&Node, bool)],
    document: &mut Document,
    issues: &mut Vec<FdxIssue>,
) -> Result<()> {
    let data = root.child("TagData");
    let labels = definitions(data);
    let occurrences = occurrences(data);
    let mut seen: BTreeSet<_> = document
        .tags
        .iter()
        .map(|tag| (tag.paragraph, tag.category.clone(), tag.item.clone()))
        .collect();
    let mut imported = Vec::new();
    let mut unresolved = 0;
    let mut first = None;
    for (index, (paragraph, (node, _))) in document.paragraphs.iter().zip(nodes).enumerate() {
        for number in node
            .elements()
            .filter(|node| node.name == "Text")
            .filter_map(|node| node.attr("TagNumber"))
        {
            if number.is_empty() || number == "0" {
                continue;
            }
            let mut resolved = false;
            for id in occurrences.get(number).into_iter().flatten() {
                if let Some(label) = labels.get(id.as_str()) {
                    resolved = true;
                    if seen.insert((
                        paragraph.id,
                        label.category.to_owned(),
                        label.item.to_owned(),
                    )) {
                        imported.push((paragraph.id, *label));
                    }
                }
            }
            if !resolved {
                unresolved += 1;
                first.get_or_insert(index + 1);
            }
        }
    }
    for (paragraph, label) in imported {
        let id = document.allocate_id()?;
        document.tags.push(Tag {
            id,
            paragraph,
            category: label.category.to_owned(),
            item: label.item.to_owned(),
        });
    }
    if unresolved > 0 {
        issues.push(issue(
            "unresolved_fdx_tags",
            "flattened",
            format!("{unresolved} FDX text run(s) reference missing tag records. Their native references are preserved."),
            unresolved,
            first,
        ));
    }
    Ok(())
}

fn next_number(table: &Node) -> u64 {
    table
        .elements()
        .filter_map(|node| node.attr("Number")?.parse::<u32>().ok())
        .map(u64::from)
        .max()
        .unwrap_or(0)
        + 1
}

struct Tables {
    categories: Node,
    definitions: Node,
    occurrences: Node,
    category_ids: BTreeMap<String, String>,
    definition_ids: BTreeMap<(String, String), String>,
    next_category: u64,
    next_definition: u64,
    next_occurrence: u64,
}

impl Tables {
    fn new(data: &Node) -> Self {
        let table = |name| data.child(name).cloned().unwrap_or_else(|| Node::new(name));
        let categories = table("TagCategories");
        let definitions = table("TagDefinitions");
        let occurrences = table("Tags");
        Self {
            category_ids: entries(Some(data), "TagCategories", "TagCategory")
                .filter_map(|node| {
                    Some((node.attr("Name")?.to_owned(), native_id(node)?.to_owned()))
                })
                .collect(),
            definition_ids: self::definitions(Some(data))
                .into_iter()
                .map(|(id, label)| {
                    (
                        (label.category.to_owned(), label.item.to_owned()),
                        id.to_owned(),
                    )
                })
                .collect(),
            next_category: next_number(&categories),
            next_definition: next_number(&definitions),
            next_occurrence: next_number(&occurrences),
            categories,
            definitions,
            occurrences,
        }
    }

    fn definition(&mut self, label: Label<'_>) -> &str {
        self.definition_ids
            .entry((label.category.to_owned(), label.item.to_owned()))
            .or_insert_with(|| {
                let category = self
                    .category_ids
                    .entry(label.category.to_owned())
                    .or_insert_with(|| {
                        let category = self.categories.elements_mut().find(|node| {
                            node.name == "TagCategory" && node.attr("Name") == Some(label.category)
                        });
                        let id = Uuid::new_v4().to_string();
                        if let Some(category) = category {
                            category.set("Id", &id);
                        } else {
                            let mut category = Node::new("TagCategory");
                            category.set("Id", &id);
                            category.set("Name", label.category);
                            category.set("Number", self.next_category.to_string());
                            category.set("Color", "#940011000000");
                            category.set("Style", "Bold");
                            self.next_category += 1;
                            self.categories.children.push(Child::Element(category));
                        }
                        id
                    });
                let id = Uuid::new_v4().to_string();
                let mut definition = Node::new("TagDefinition");
                definition.set("CatId", category.as_str());
                definition.set("Id", &id);
                definition.set("Label", label.item);
                definition.set("Number", self.next_definition.to_string());
                self.next_definition += 1;
                self.definitions.children.push(Child::Element(definition));
                id
            })
    }

    fn occurrence(&mut self, ids: &[String]) -> String {
        let number = self.next_occurrence.to_string();
        self.next_occurrence += 1;
        let mut tag = Node::new("Tag");
        tag.set("Number", &number);
        for id in ids {
            let mut definition = Node::new("DefId");
            definition.children.push(Child::Text(id.clone()));
            tag.children.push(Child::Element(definition));
        }
        self.occurrences.children.push(Child::Element(tag));
        number
    }
}

// Only infer a range when the label identifies one whole phrase in the paragraph.
// Existing native ranges can have different text, such as "key" tagged as "Brass key".
fn unique_phrase(
    value: &str,
    lowercase: &str,
    boundaries: &[usize],
    phrase: &str,
) -> Option<Range<usize>> {
    let phrase = phrase.trim().to_lowercase();
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut ranges = lowercase.char_indices().filter_map(|(offset, _)| {
        if !lowercase[offset..].starts_with(&phrase) {
            return None;
        }
        let start = *boundaries.get(offset)?;
        let end = *boundaries.get(offset + phrase.len())?;
        (start != usize::MAX
            && end != usize::MAX
            && !value[..start].chars().next_back().is_some_and(word)
            && !value[end..].chars().next().is_some_and(word))
        .then_some(start..end)
    });
    let first = ranges.next()?;
    ranges.next().is_none().then_some(first)
}

fn patch_paragraph(
    paragraph: &mut Node,
    requested: &BTreeSet<Label<'_>>,
    labels: &BTreeMap<&str, Label<'_>>,
    occurrences: &BTreeMap<&str, Vec<String>>,
    tables: &mut Tables,
) -> usize {
    let mut represented = BTreeSet::new();
    let mut replacement_numbers = BTreeMap::new();
    let mut occupied = Vec::new();
    let mut offset = 0;
    for run in paragraph.elements_mut().filter(|node| node.name == "Text") {
        let end = offset + run.text().len();
        if let Some(number) = run
            .attr("TagNumber")
            .filter(|number| !number.is_empty() && *number != "0")
        {
            if let Some(ids) = occurrences.get(number) {
                let kept: Vec<_> = ids
                    .iter()
                    .filter(|id| {
                        labels.get(id.as_str()).is_none_or(|label| {
                            if end > offset && requested.contains(label) {
                                represented.insert(*label);
                                true
                            } else {
                                false
                            }
                        })
                    })
                    .cloned()
                    .collect();
                if kept.is_empty() {
                    run.remove("TagNumber");
                } else if kept.len() != ids.len() {
                    let number = replacement_numbers
                        .entry(number.to_owned())
                        .or_insert_with(|| tables.occurrence(&kept));
                    run.set("TagNumber", number.as_str());
                }
            }
            if run.attr("TagNumber").is_some() && end > offset {
                occupied.push(offset..end);
            }
        }
        offset = end;
    }

    let mut additions: Vec<(Range<usize>, Vec<Label<'_>>)> = Vec::new();
    if represented.len() < requested.len() {
        let value = text(paragraph);
        let mut lowercase = String::new();
        let mut boundaries = Vec::new();
        for (offset, character) in value.char_indices() {
            boundaries.resize(lowercase.len(), usize::MAX);
            boundaries.push(offset);
            lowercase.extend(character.to_lowercase());
        }
        boundaries.resize(lowercase.len(), usize::MAX);
        boundaries.push(value.len());
        for &label in requested.difference(&represented) {
            if let Some(range) = unique_phrase(&value, &lowercase, &boundaries, label.item)
                && !occupied
                    .iter()
                    .any(|other| other.start < range.end && range.start < other.end)
            {
                additions.push((range, vec![label]));
            }
        }
    }
    // Two categories can refer to the same range. With partially overlapping
    // phrases, the earlier phrase takes precedence since FDX has one number per run.
    additions.sort_by_key(|(range, _)| (range.start, range.end));
    let mut accepted: Vec<(Range<usize>, Vec<Label<'_>>)> = Vec::new();
    for (range, labels) in additions {
        if let Some((last, last_labels)) = accepted.last_mut() {
            if *last == range {
                last_labels.extend(labels);
                continue;
            }
            if last.end > range.start {
                continue;
            }
        }
        accepted.push((range, labels));
    }
    let total = represented.len()
        + accepted
            .iter()
            .map(|(_, labels)| labels.len())
            .sum::<usize>();
    if accepted.is_empty() {
        return total;
    }
    let mut ranges = accepted
        .into_iter()
        .map(|(range, labels)| {
            let ids: Vec<_> = labels
                .into_iter()
                .map(|label| tables.definition(label).to_owned())
                .collect();
            (range, tables.occurrence(&ids))
        })
        .peekable();
    let mut output = Vec::new();
    let mut offset = 0;
    for child in std::mem::take(&mut paragraph.children) {
        let Child::Element(run) = child else {
            output.push(child);
            continue;
        };
        if run.name != "Text" {
            output.push(Child::Element(run));
            continue;
        }
        let value = run.text();
        let end = offset + value.len();
        let mut cursor = offset;
        if !ranges.peek().is_some_and(|(range, _)| range.start < end) || value.is_empty() {
            output.push(Child::Element(run));
        } else {
            let mut push = |start, stop, number: Option<&str>| {
                if stop > start {
                    let mut part = run.clone();
                    part.children = vec![Child::Text(value[start - offset..stop - offset].into())];
                    if let Some(number) = number {
                        part.set("TagNumber", number);
                    }
                    output.push(Child::Element(part));
                }
            };
            while let Some((range, number)) = ranges.peek().filter(|(range, _)| range.start < end) {
                push(cursor, range.start, None);
                push(cursor.max(range.start), end.min(range.end), Some(number));
                cursor = end.min(range.end);
                if range.end > end {
                    break;
                }
                ranges.next();
            }
            push(cursor, end, None);
        }
        offset = end;
    }
    paragraph.children = output;
    total
}

pub(super) fn write(document: &Document, root: &mut Node, content: &mut Node) -> usize {
    let mut by_paragraph = BTreeMap::<Id, BTreeSet<Label<'_>>>::new();
    for tag in &document.tags {
        by_paragraph
            .entry(tag.paragraph)
            .or_default()
            .insert(tag.into());
    }
    let mut data = root
        .child("TagData")
        .cloned()
        .unwrap_or_else(|| Node::new("TagData"));
    let labels = definitions(Some(&data));
    let occurrences = occurrences(Some(&data));
    if by_paragraph.is_empty() && occurrences.is_empty() {
        return 0;
    }
    let mut tables = Tables::new(&data);
    fn visit(
        node: &mut Node,
        by_paragraph: &BTreeMap<Id, BTreeSet<Label<'_>>>,
        labels: &BTreeMap<&str, Label<'_>>,
        occurrences: &BTreeMap<&str, Vec<String>>,
        tables: &mut Tables,
    ) -> usize {
        if node.name == "Paragraph"
            && let Some(id) = node
                .attr("ScriptCraftId")
                .and_then(|id| id.parse::<Id>().ok())
        {
            let empty = BTreeSet::new();
            return patch_paragraph(
                node,
                by_paragraph.get(&id).unwrap_or(&empty),
                labels,
                occurrences,
                tables,
            );
        }
        node.elements_mut()
            .filter(|node| matches!(node.name.as_str(), "Paragraph" | "DualDialogue"))
            .map(|node| visit(node, by_paragraph, labels, occurrences, tables))
            .sum()
    }
    let represented = visit(content, &by_paragraph, &labels, &occurrences, &mut tables);
    if !tables.occurrences.children.is_empty() {
        data.put(tables.categories);
        data.put(tables.definitions);
        data.put(tables.occurrences);
        root.put(data);
    }
    by_paragraph
        .values()
        .map(BTreeSet::len)
        .sum::<usize>()
        .saturating_sub(represented)
}
