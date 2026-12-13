//! Document-level spelling exceptions in Final Draft.
use super::{Child, Node};
use scrupulous_studio_doc::Document;
use std::collections::BTreeSet;

pub(super) const NATIVE_IGNORED_WORDS: &str = "NativeIgnoredWords";

fn word_list(root: &Node) -> Option<&Node> {
    root.child("SpellCheckIgnoreLists")?.child("IgnoredWords")
}

fn valid_word(word: &str) -> bool {
    word.chars().count() <= 64
        && word.chars().any(char::is_alphanumeric)
        && !word.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn normalized(words: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    words
        .into_iter()
        .filter_map(|value| {
            let word = value.trim();
            (valid_word(word) && seen.insert(word.to_lowercase())).then(|| word.to_owned())
        })
        .take(500)
        .collect()
}

pub(super) fn read(root: &Node, document: &mut Document) {
    let list = word_list(root);
    let native_authority = root
        .child("ScriptCraftData")
        .and_then(|data| data.attr(NATIVE_IGNORED_WORDS))
        == Some("Yes");
    if list.is_none() && !native_authority {
        return;
    }
    let words = list
        .into_iter()
        .flat_map(Node::elements)
        .filter(|node| node.name == "Word")
        .map(Node::text);
    // Earlier Scrupulous FDX exports stored these exceptions only in private data.
    let legacy = std::mem::take(&mut document.writer_preferences.ignored_words);
    let legacy = legacy.into_iter().filter(|_| !native_authority);
    document.writer_preferences.ignored_words = normalized(words.chain(legacy));
}

pub(super) fn write(root: &mut Node, document: &Document) {
    let words = &document.writer_preferences.ignored_words;
    let original = word_list(root);
    let entries = || {
        original
            .into_iter()
            .flat_map(Node::elements)
            .filter(|node| node.name == "Word")
    };
    if normalized(entries().map(Node::text)) == *words {
        return;
    }

    let mut table = root
        .child("SpellCheckIgnoreLists")
        .cloned()
        .unwrap_or_else(|| Node::new("SpellCheckIgnoreLists"));
    if table.child("IgnoredRanges").is_none() {
        table
            .children
            .insert(0, Child::Element(Node::new("IgnoredRanges")));
    }
    let mut list = original
        .cloned()
        .unwrap_or_else(|| Node::new("IgnoredWords"));
    list.children
        .retain(|child| !matches!(child, Child::Element(node) if node.name == "Word"));
    for value in words {
        let word = entries()
            .find(|node| node.text() == *value)
            .cloned()
            .unwrap_or_else(|| {
                let mut node = Node::new("Word");
                node.children.push(Child::Text(value.clone()));
                node
            });
        list.children.push(Child::Element(word));
    }
    table.put(list);
    root.put(table);
}
