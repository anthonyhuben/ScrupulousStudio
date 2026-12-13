//! Preserve revision 6 running text layout and formatting through template edits.
use super::{
    Child, Node, make_header_text_node, parse_header_or_footer_container, parse_header_paragraph,
    patch_text, replace_text_children, tokenize_header_text,
};
use std::collections::{BTreeMap, VecDeque};

pub(super) fn patch(source: &Node, generated: &Node) -> Node {
    let mut result = source.clone();
    let template = parse_header_or_footer_container(generated);
    let mut zones = template.splitn(3, '\t');
    let zones = std::array::from_fn::<_, 3, _>(|_| zones.next().unwrap_or(""));
    let row_count = source.elements().filter(|n| n.name == "Paragraph").count();

    if row_count == 1 && patch_single_row(&mut result, generated, &template, zones) {
        return result;
    }

    if row_count > 1 && patch_multiline(&mut result, zones) {
        return result;
    }

    // An edit can change the number of lines or alignment zones. Keep any foreign
    // container data even when the native paragraph geometry cannot be reused.
    let first_row = result
        .children
        .iter()
        .position(|child| matches!(child, Child::Element(row) if row.name == "Paragraph"))
        .unwrap_or(result.children.len());
    result
        .children
        .retain(|child| !matches!(child, Child::Element(row) if row.name == "Paragraph"));
    result
        .children
        .splice(first_row..first_row, generated.children.iter().cloned());
    result
}

fn patch_single_row(
    container: &mut Node,
    generated: &Node,
    template: &str,
    zones: [&str; 3],
) -> bool {
    let Some(row) = container.elements_mut().find(|n| n.name == "Paragraph") else {
        return false;
    };
    let Some(generated_row) = generated.child("Paragraph") else {
        return false;
    };
    let alignment = zone(row);
    let same_zone = zones
        .iter()
        .enumerate()
        .all(|(index, text)| index == alignment || text.is_empty());
    let tabbed = parse_header_paragraph(row).contains('\t')
        || (alignment == 0 && row.child("Tabstops").is_some());
    let logical_text = if tabbed || same_zone {
        if tabbed { template } else { zones[alignment] }
    } else {
        // The editor moved text into a different alignment zone.
        if alignment != zone(generated_row) {
            for key in ["Alignment", "RightIndent"] {
                if let Some(value) = generated_row.attr(key) {
                    row.set(key, value);
                }
            }
        }
        if row.child("Tabstops").is_none()
            && let Some(stops) = generated_row.child("Tabstops")
        {
            row.put(stops.clone());
        }
        patch_paragraph(row, &parse_header_paragraph(generated_row));
        return true;
    };
    // A blank native footer still needs its text placeholder and formatting.
    let value = if logical_text.is_empty() {
        " "
    } else {
        logical_text
    };
    patch_paragraph(row, value);
    true
}

fn zone(paragraph: &Node) -> usize {
    match paragraph.attr("Alignment") {
        Some("Right") => 2,
        Some("Center") => 1,
        _ => 0,
    }
}

fn patch_multiline(container: &mut Node, zones: [&str; 3]) -> bool {
    let mut counts = [0; 3];
    for row in container.elements().filter(|n| n.name == "Paragraph") {
        if parse_header_paragraph(row).contains('\t') {
            return false;
        }
        counts[zone(row)] += 1;
    }
    let mut lines = zones.map(|zone| zone.split('\n'));
    for ((&count, &text), lines) in counts.iter().zip(&zones).zip(&lines) {
        if !(count == 0 && text.is_empty()) && count != lines.clone().count() {
            return false;
        }
    }
    for row in container.elements_mut().filter(|n| n.name == "Paragraph") {
        if let Some(text) = lines[zone(row)].next() {
            patch_paragraph(row, text);
        }
    }
    true
}

enum Anchor<'a> {
    Tab,
    Field(&'a str),
}

fn anchor(node: &Node) -> Option<Anchor<'_>> {
    if node.name == "Text" && node.text() == "\t" {
        return Some(Anchor::Tab);
    }
    if node.name != "DynamicLabel" {
        return None;
    }
    match node.attr("Type")? {
        "" => None,
        "Page" => Some(Anchor::Field("Page #")),
        "Date" => Some(Anchor::Field("Last Revised")),
        key => Some(Anchor::Field(key)),
    }
}

fn split_tabs(node: Node) -> Vec<Node> {
    if node.name != "Text" {
        return vec![node];
    }
    let value = node.text();
    let tabs = value.matches('\t').take(3).count();
    if !(1..=2).contains(&tabs) || value == "\t" {
        return vec![node];
    }
    let mut parts = Vec::new();
    for segment in value.split_inclusive('\t') {
        let mut push = |part: &str| {
            let run = if parts.is_empty() {
                let mut run = node.clone();
                replace_text_children(&mut run, part);
                run
            } else {
                let mut run = Node::new("Text");
                run.attrs.clone_from(&node.attrs);
                run.remove("id");
                run.children = vec![Child::Text(part.to_owned())];
                run
            };
            parts.push(run);
        };
        if let Some(text) = segment.strip_suffix('\t') {
            if !text.is_empty() {
                push(text);
            }
            push("\t");
        } else {
            push(segment);
        }
    }
    parts
}

fn inherited_font(node: &mut Node, fallback: Option<&Node>) {
    if let Some(source) = fallback {
        for key in ["Font", "Size", "Style", "Color", "Background"] {
            if let Some(value) = source.attr(key) {
                node.set(key, value);
            } else {
                node.remove(key);
            }
        }
    }
}

fn patch_paragraph(paragraph: &mut Node, value: &str) {
    if parse_header_paragraph(paragraph) == value {
        return;
    }
    let mut old = Vec::new();
    for child in std::mem::take(&mut paragraph.children) {
        match child {
            Child::Element(node) => old.extend(split_tabs(node).into_iter().map(Child::Element)),
            child => old.push(child),
        }
    }
    let mut new: Vec<_> = tokenize_header_text(value)
        .into_iter()
        .flat_map(split_tabs)
        .collect();
    let fallback = old.iter().find_map(|child| match child {
        Child::Element(node) if matches!(node.name.as_str(), "Text" | "DynamicLabel") => Some(node),
        _ => None,
    });
    let mut tabs = VecDeque::new();
    let mut fields = BTreeMap::<&str, VecDeque<usize>>::new();
    for (index, child) in old.iter().enumerate() {
        if let Child::Element(node) = child {
            match anchor(node) {
                Some(Anchor::Tab) => tabs.push_back(index),
                Some(Anchor::Field(key)) => fields.entry(key).or_default().push_back(index),
                None => {}
            }
        }
    }
    let mut old_start = 0;
    let mut new_start = 0;
    let mut output = Vec::new();
    for new_index in 0..new.len() {
        let previous = match anchor(&new[new_index]) {
            Some(Anchor::Tab) => tabs.pop_front(),
            Some(Anchor::Field(key)) => fields.get_mut(key).and_then(VecDeque::pop_front),
            None => continue,
        };
        let Some(old_index) = previous else {
            inherited_font(&mut new[new_index], fallback);
            continue;
        };
        let Child::Element(source) = &old[old_index] else {
            continue;
        };
        if old_index < old_start {
            // The marker moved across another matched marker. Retain its native attributes.
            new[new_index] = source.clone();
            continue;
        }
        patch_gap(
            &mut output,
            &old[old_start..old_index],
            &new[new_start..new_index],
            fallback,
        );
        output.push(Child::Element(source.clone()));
        old_start = old_index + 1;
        new_start = new_index + 1;
    }
    patch_gap(&mut output, &old[old_start..], &new[new_start..], fallback);
    paragraph.children = output;
}

fn patch_gap(output: &mut Vec<Child>, before: &[Child], desired: &[Node], fallback: Option<&Node>) {
    let mut value = String::new();
    let mut inserted = Vec::new();
    for node in desired {
        if node.name == "Text" && anchor(node).is_none() {
            value.push_str(&node.text());
        } else {
            inserted.push((value.len(), node));
        }
    }

    let mut gap = Node::new("Paragraph");
    gap.children.extend(
        before
            .iter()
            .filter(|child| !matches!(child, Child::Element(node) if anchor(node).is_some()))
            .cloned(),
    );
    let had_text = gap.child("Text").is_some();
    if had_text || !value.is_empty() {
        patch_text(&mut gap, &value);
    }
    let mut offset = 0;
    let mut inserted = inserted.into_iter().peekable();
    for child in gap.children {
        let Child::Element(mut run) = child else {
            output.push(child);
            continue;
        };
        if run.name != "Text" {
            // Known layout nodes follow the visible content.
            if run.name == "Tabstops" && offset == value.len() {
                output.extend(
                    inserted
                        .by_ref()
                        .map(|(_, label)| Child::Element(label.clone())),
                );
            }
            output.push(Child::Element(run));
            continue;
        }
        if !had_text {
            let mut styled = make_header_text_node(run.text());
            inherited_font(&mut styled, fallback);
            run = styled;
        }
        let text = run.text();
        let mut start = 0;
        while let Some(&(position, label)) = inserted.peek() {
            if position > offset + text.len() {
                break;
            }
            let end = position.saturating_sub(offset);
            if end > start {
                let mut part = run.clone();
                if start != 0 {
                    part.remove("id");
                }
                replace_text_children(&mut part, &text[start..end]);
                output.push(Child::Element(part));
            }
            output.push(Child::Element(label.clone()));
            inserted.next();
            start = end;
        }
        if start == 0 || start < text.len() {
            if start != 0 {
                run.remove("id");
                replace_text_children(&mut run, &text[start..]);
            }
            output.push(Child::Element(run));
        }
        offset += text.len();
    }
    output.extend(inserted.map(|(_, label)| Child::Element(label.clone())));
}

#[cfg(test)]
mod tests {
    use super::super::{read, write, xml};


    #[test]
    fn final_draft_13_preserves_aligned_multiline_rows_and_native_run_formatting() {
        let input = r#"<FinalDraft DocumentType="Script" Version="6">
          <Content><Paragraph Type="Action"><Text>Screenplay.</Text></Paragraph></Content>
          <HeaderAndFooter>
            <Header Vendor="header">
              <Paragraph Alignment="Left" id="left"><Text Font="First">KEEP </Text><Text Font="Second">Draft</Text><Meta Flag="native"/></Paragraph>
              <Paragraph Alignment="Left" id="next"><Text>Second line</Text></Paragraph>
              <Paragraph Alignment="Right" id="page"><DynamicLabel Type="Page" Style="Bold"/><Text>.</Text></Paragraph>
            </Header>
          </HeaderAndFooter>
        </FinalDraft>"#;
        let mut document = read(input).unwrap();
        document.header_footer.header = "KEEP Final\nSecond line\t\t{{Page}} of {{Title}}".into();
        let exported = write(&document).unwrap();
        let tree = xml::parse(&exported).unwrap();
        let header = tree
            .child("HeaderAndFooter")
            .unwrap()
            .child("Header")
            .unwrap();
        assert_eq!(header.attr("Vendor"), Some("header"));
        let rows: Vec<_> = header
            .elements()
            .filter(|n| n.name == "Paragraph")
            .collect();
        assert_eq!(
            rows.iter().map(|row| row.attr("id")).collect::<Vec<_>>(),
            [Some("left"), Some("next"), Some("page")]
        );
        let mut first_runs = rows[0].elements().filter(|n| n.name == "Text");
        let first = first_runs.next().unwrap();
        let second = first_runs.next().unwrap();
        assert_eq!(
            (first.attr("Font"), first.text().as_str()),
            (Some("First"), "KEEP ")
        );
        assert_eq!(
            (second.attr("Font"), second.text().as_str()),
            (Some("Second"), "Final")
        );
        assert_eq!(rows[0].child("Meta").unwrap().attr("Flag"), Some("native"));
        let page = rows[2].child("DynamicLabel").unwrap();
        assert_eq!(page.attr("Type"), Some("Page"));
        assert_eq!(page.attr("Style"), Some("Bold"));
        assert_eq!(
            read(&exported).unwrap().header_footer.header,
            document.header_footer.header
        );
    }

    #[test]
    fn final_draft_13_treats_native_tab_positions_as_formatting_boundaries() {
        let input = r#"<FinalDraft DocumentType="Script" Version="6">
          <Content><Paragraph Type="Action"><Text>Screenplay.</Text></Paragraph></Content>
          <HeaderAndFooter>
            <Header>
              <Paragraph Alignment="Left" id="header" RightIndent="-0.95">
                <Text Font="Left Font">Alpha&#9;</Text>
                <Text Font="Center Font">Bravo</Text><Text>&#9;</Text>
                <Text Font="Right Font">Charlie</Text>
                <Tabstops><Tabstop Type="Right" Position="7.08"/></Tabstops>
              </Paragraph>
            </Header>
          </HeaderAndFooter>
        </FinalDraft>"#;
        let mut document = read(input).unwrap();
        document.header_footer.header = "Delta\tEcho\tFoxtrot".into();
        let exported = write(&document).unwrap();
        let tree = xml::parse(&exported).unwrap();
        let row = tree
            .child("HeaderAndFooter")
            .unwrap()
            .child("Header")
            .unwrap()
            .child("Paragraph")
            .unwrap();
        assert_eq!(row.attr("id"), Some("header"));
        assert_eq!(row.attr("RightIndent"), Some("-0.95"));
        assert_eq!(
            row.child("Tabstops")
                .unwrap()
                .child("Tabstop")
                .unwrap()
                .attr("Position"),
            Some("7.08")
        );
        let formatted: Vec<_> = row
            .elements()
            .filter(|node| node.name == "Text" && node.text() != "\t")
            .map(|node| (node.text(), node.attr("Font")))
            .collect();
        assert_eq!(
            formatted,
            [
                ("Delta".into(), Some("Left Font")),
                ("Echo".into(), Some("Center Font")),
                ("Foxtrot".into(), Some("Right Font")),
            ]
        );
        assert_eq!(
            read(&exported).unwrap().header_footer.header,
            document.header_footer.header
        );
    }
}
