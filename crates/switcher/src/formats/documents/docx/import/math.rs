//! Convert common Office Math structures into readable, editable text.
use super::{XmlChild, XmlNode, descendant_text};

fn child_text(node: &XmlNode, name: &str) -> String {
    node.child(name).map(text).unwrap_or_default()
}

fn property<'a>(node: &'a XmlNode, group: &str, name: &str) -> Option<&'a str> {
    node.child(group)?.child(name)?.attr("val")
}

fn contents(node: &XmlNode) -> String {
    node.children
        .iter()
        .filter_map(|child| match child {
            XmlChild::Element(element) => Some(text(element)),
            XmlChild::Text(_) => None,
        })
        .collect()
}

fn script(base: String, operator: char, value: String) -> String {
    if value.is_empty() {
        base
    } else {
        format!("{base}{operator}({value})")
    }
}

pub(super) fn text(node: &XmlNode) -> String {
    match node.name.as_str() {
        "t" => descendant_text(node),
        "f" => format!(
            "({})/({})",
            child_text(node, "num"),
            child_text(node, "den")
        ),
        "sSup" => script(child_text(node, "e"), '^', child_text(node, "sup")),
        "sSub" => script(child_text(node, "e"), '_', child_text(node, "sub")),
        "sSubSup" => script(
            script(child_text(node, "e"), '_', child_text(node, "sub")),
            '^',
            child_text(node, "sup"),
        ),
        "sPre" => format!(
            "{}{}",
            script(String::new(), '_', child_text(node, "sub")),
            script(child_text(node, "e"), '^', child_text(node, "sup"))
        ),
        "rad" => {
            let degree = child_text(node, "deg");
            let value = child_text(node, "e");
            if degree.is_empty() || property(node, "radPr", "degHide") == Some("1") {
                format!("√({value})")
            } else {
                format!("root({degree}, {value})")
            }
        }
        "d" => {
            let begin = property(node, "dPr", "begChr").unwrap_or("(");
            let end = property(node, "dPr", "endChr").unwrap_or(")");
            let separator = property(node, "dPr", "sepChr").unwrap_or("|");
            let values = node
                .children_named("e")
                .map(text)
                .collect::<Vec<_>>()
                .join(separator);
            format!("{begin}{values}{end}")
        }
        "nary" => {
            let symbol = property(node, "naryPr", "chr").unwrap_or("∫");
            let base = script(symbol.to_owned(), '_', child_text(node, "sub"));
            let base = script(base, '^', child_text(node, "sup"));
            format!("{base} {}", child_text(node, "e"))
        }
        "limLow" => script(child_text(node, "e"), '_', child_text(node, "lim")),
        "limUpp" => script(child_text(node, "e"), '^', child_text(node, "lim")),
        "func" => format!("{}({})", child_text(node, "fName"), child_text(node, "e")),
        "m" => {
            let rows = node
                .children_named("mr")
                .map(|row| {
                    row.children_named("e")
                        .map(text)
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .collect::<Vec<_>>()
                .join("; ");
            format!("[{rows}]")
        }
        "eqArr" => node
            .children_named("e")
            .map(text)
            .collect::<Vec<_>>()
            .join("; "),
        name if name.ends_with("Pr") || name == "ctrlPr" => String::new(),
        _ => contents(node),
    }
}
