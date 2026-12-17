//! Optional local evaluation. No source text is included in the output.
use super::super::{Element, classify_imported_screenplay};
use std::{collections::BTreeMap, path::PathBuf};

#[test]
#[ignore = "requires SCRUPULOUS_SCREENPLAY_CORPUS pointing to a directory of Scruple files"]
fn evaluate_untyped_screenplay_elements() {
    let directory = PathBuf::from(
        std::env::var_os("SCRUPULOUS_SCREENPLAY_CORPUS").expect("set corpus directory"),
    );
    let mut paths: Vec<_> = std::fs::read_dir(directory)
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "scrupule"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty());
    let mut confusion = BTreeMap::<(&str, &str), usize>::new();
    let mut shot_misses = BTreeMap::<(&str, &str), usize>::new();
    let mut files = 0;
    for path in paths {
        let source = std::fs::read_to_string(path).unwrap();
        let mut doc = crate::scruple::read(&source).unwrap();
        let mut expected = BTreeMap::new();
        let mut shot_prefixes = BTreeMap::new();
        for paragraph in &mut doc.paragraphs {
            if paragraph.kind == Element::Shot {
                let upper = paragraph.text.trim().to_uppercase();
                let prefix = ["ANGLE", "CLOSE", "ON ", "BACK", "FADE", "INSERT", "POV"]
                    .into_iter()
                    .find(|prefix| upper.starts_with(prefix))
                    .unwrap_or("other");
                shot_prefixes.insert(paragraph.id, prefix);
            }
            if matches!(
                paragraph.kind,
                Element::Action
                    | Element::Character
                    | Element::Dialogue
                    | Element::Parenthetical
                    | Element::SceneHeading
                    | Element::Shot
                    | Element::Transition
            ) {
                expected.insert(paragraph.id, paragraph.kind.label());
                paragraph.kind = Element::Action;
            }
            paragraph.text = scrupulous_studio_doc::emphasis::plain_text(&paragraph.text);
        }
        classify_imported_screenplay(&mut doc);
        for paragraph in &doc.paragraphs {
            if let Some(prefix) = shot_prefixes.get(&paragraph.id)
                && paragraph.kind != Element::Shot
            {
                *shot_misses
                    .entry((prefix, paragraph.kind.label()))
                    .or_default() += 1;
            }
            if let Some(before) = expected.get(&paragraph.id) {
                *confusion
                    .entry((*before, paragraph.kind.label()))
                    .or_default() += 1;
            }
        }
        files += 1;
    }
    let kinds = [
        "Action",
        "Character",
        "Dialogue",
        "Parenthetical",
        "Scene Heading",
        "Shot",
        "Transition",
    ];
    println!("Files: {files}");
    for kind in kinds {
        let actual: usize = confusion
            .iter()
            .filter(|((a, _), _)| *a == kind)
            .map(|(_, n)| n)
            .sum();
        let predicted: usize = confusion
            .iter()
            .filter(|((_, b), _)| *b == kind)
            .map(|(_, n)| n)
            .sum();
        let correct = confusion.get(&(kind, kind)).copied().unwrap_or(0);
        println!(
            "{kind:14} n={actual:6} precision={:5.1}% recall={:5.1}%",
            100.0 * correct as f64 / predicted.max(1) as f64,
            100.0 * correct as f64 / actual.max(1) as f64
        );
    }
    let mut errors: Vec<_> = confusion.iter().filter(|((a, b), _)| a != b).collect();
    errors.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
    println!(
        "Largest confusions: {:?}",
        errors.into_iter().take(12).collect::<Vec<_>>()
    );
    println!("Shot misses by generic prefix: {shot_misses:?}");
}
