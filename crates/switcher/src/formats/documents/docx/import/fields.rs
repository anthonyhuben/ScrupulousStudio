//! Hide field instructions while retaining cached results, including nested fields.
use super::{XmlChild, XmlNode};
use std::collections::BTreeSet;

fn selected_branch(node: &XmlNode) -> Option<&XmlNode> {
    node.children_named("Choice")
        .next()
        .or_else(|| node.child("Fallback"))
}

fn markers(
    node: &XmlNode,
    index: &mut usize,
    open: &mut Vec<(usize, Option<usize>)>,
    valid: &mut BTreeSet<usize>,
) {
    match node.name.as_str() {
        "pPr" | "rPr" | "del" | "moveFrom" | "txbxContent" => return,
        "AlternateContent" => {
            if let Some(branch) = selected_branch(node) {
                markers(branch, index, open, valid);
            }
            return;
        }
        "fldChar" => {
            let at = *index;
            *index += 1;
            match node.attr("fldCharType") {
                Some("begin") => open.push((at, None)),
                Some("separate") => {
                    if let Some((_, separate)) = open.last_mut() {
                        *separate = Some(at);
                    }
                }
                Some("end") => {
                    if let Some((begin, separate)) = open.pop() {
                        valid.insert(begin);
                        valid.extend(separate);
                        valid.insert(at);
                    }
                }
                _ => {}
            }
            return;
        }
        _ => {}
    }
    for child in &node.children {
        if let XmlChild::Element(element) = child {
            markers(element, index, open, valid);
        }
    }
}

fn hide_instructions(
    node: &mut XmlNode,
    index: &mut usize,
    valid: &BTreeSet<usize>,
    results: &mut Vec<bool>,
) {
    match node.name.as_str() {
        "pPr" | "rPr" | "del" | "moveFrom" => return,
        "txbxContent" => {
            prepare_story(node);
            return;
        }
        "fldChar" => {
            let at = *index;
            *index += 1;
            if valid.contains(&at) {
                match node.attr("fldCharType") {
                    Some("begin") => results.push(false),
                    Some("separate") => {
                        if let Some(result) = results.last_mut() {
                            *result = true;
                        }
                    }
                    Some("end") => {
                        results.pop();
                    }
                    _ => {}
                }
            }
            return;
        }
        "t" if results.iter().any(|result| !result) => {
            node.children.clear();
            return;
        }
        "AlternateContent" => {
            let branch_name = if node.child("Choice").is_some() {
                "Choice"
            } else {
                "Fallback"
            };
            for child in &mut node.children {
                if let XmlChild::Element(element) = child
                    && element.name == branch_name
                {
                    hide_instructions(element, index, valid, results);
                    break;
                }
            }
            return;
        }
        _ => {}
    }
    for child in &mut node.children {
        if let XmlChild::Element(element) = child {
            hide_instructions(element, index, valid, results);
        }
    }
}

/// Ignore unbalanced markers so a damaged field cannot hide the rest of the story.
pub(super) fn prepare_story(root: &mut XmlNode) {
    let mut valid = BTreeSet::new();
    // Text boxes form independent stories.
    if root.name == "txbxContent" {
        let mut index = 0;
        let mut open = Vec::new();
        for child in &root.children {
            if let XmlChild::Element(element) = child {
                markers(element, &mut index, &mut open, &mut valid);
            }
        }
    } else {
        markers(root, &mut 0, &mut Vec::new(), &mut valid);
    }
    if root.name == "txbxContent" {
        let mut index = 0;
        let mut results = Vec::new();
        for child in &mut root.children {
            if let XmlChild::Element(element) = child {
                hide_instructions(element, &mut index, &valid, &mut results);
            }
        }
    } else {
        hide_instructions(root, &mut 0, &valid, &mut Vec::new());
    }
}
