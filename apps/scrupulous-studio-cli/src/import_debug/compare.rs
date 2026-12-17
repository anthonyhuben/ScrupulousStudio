use super::{
    Document, ImportOutcome, ImportProbeMode, TitleField, formats, inspect_outcome, parse_adapter,
    parse_mode, print_json, read_input,
};
use crate::{SequenceEdit, sequence_alignment};
use scrupulous_studio_doc::{Element, Paragraph, emphasis::plain_text};
use serde::Serialize;
use std::{error::Error, path::Path};

#[derive(Serialize)]
struct ImportSide<'a> {
    path: &'a str,
    mode: ImportProbeMode,
    read_error: Option<String>,
    outcome: Option<ImportOutcome>,
}

fn import_side(path: &str, mode: ImportProbeMode) -> (ImportSide<'_>, Option<Document>) {
    let input = Path::new(path);
    let limit = if mode == ImportProbeMode::Path {
        scrupulous_switcher::max_input_bytes(input)
    } else {
        scrupulous_switcher::MAX_PDF_IMPORT_BYTES
    };
    let mut side = ImportSide {
        path,
        mode,
        read_error: None,
        outcome: None,
    };
    match read_input(input, limit) {
        Ok(bytes) => {
            let (outcome, document) = inspect_outcome(input, &bytes, mode, false);
            side.outcome = Some(outcome);
            (side, document)
        }
        Err(error) => {
            side.read_error = Some(error.to_string());
            (side, None)
        }
    }
}

#[derive(Default, Serialize)]
struct Comparison {
    changed: bool,
    alignment_limited: bool,
    document_fields: Vec<&'static str>,
    title_fields: Vec<TitleField>,
    added: usize,
    removed: usize,
    modified: usize,
    paragraph_changes: Vec<ParagraphChange>,
    omitted_changes: usize,
}

#[derive(Serialize)]
struct ParagraphChange {
    change: &'static str,
    before: Option<ParagraphLocation>,
    after: Option<ParagraphLocation>,
    fields: Vec<&'static str>,
}

#[derive(Serialize)]
struct ParagraphLocation {
    index: usize,
    kind: Element,
    #[serde(skip_serializing_if = "Option::is_none")]
    text_preview: Option<String>,
}

fn paragraph_fields(a: &Paragraph, b: &Paragraph, same_text: bool) -> Vec<&'static str> {
    [
        ("text", !same_text),
        ("inline_markup", same_text && a.text != b.text),
        ("kind", a.kind != b.kind),
        (
            "style",
            a.style != b.style
                || a.style_ranges != b.style_ranges
                || a.style_override != b.style_override,
        ),
        ("format_override", a.format_override != b.format_override),
        ("scene_number", a.scene_number != b.scene_number),
        ("synopsis", a.synopsis != b.synopsis),
        ("dual", a.dual != b.dual),
        ("omitted", a.omitted != b.omitted),
        ("subtitle_timing", a.subtitle_timing != b.subtitle_timing),
    ]
    .into_iter()
    .filter_map(|(field, changed)| changed.then_some(field))
    .collect()
}

impl Comparison {
    fn record(
        &mut self,
        before: Option<(usize, &Paragraph, &str)>,
        after: Option<(usize, &Paragraph, &str)>,
        include_text: bool,
    ) {
        let (change, fields) = match (before, after) {
            (Some((_, a, text_a)), Some((_, b, text_b))) => {
                let fields = paragraph_fields(a, b, text_a == text_b);
                if fields.is_empty() {
                    return;
                }
                self.modified += 1;
                ("modified", fields)
            }
            (Some(_), None) => {
                self.removed += 1;
                ("removed", Vec::new())
            }
            (None, Some(_)) => {
                self.added += 1;
                ("added", Vec::new())
            }
            (None, None) => return,
        };
        if self.paragraph_changes.len() >= 100 {
            self.omitted_changes += 1;
            return;
        }
        let location = |(index, paragraph, text): (usize, &Paragraph, &str)| ParagraphLocation {
            index: index + 1,
            kind: paragraph.kind,
            text_preview: include_text.then(|| {
                let mut chars = text.chars();
                let mut preview: String = chars.by_ref().take(200).collect();
                if chars.next().is_some() {
                    preview.push('…');
                }
                preview
            }),
        };
        self.paragraph_changes.push(ParagraphChange {
            change,
            before: before.map(location),
            after: after.map(location),
            fields,
        });
    }
}

fn compare_documents(before: &Document, after: &Document, include_text: bool) -> Comparison {
    let before_text: Vec<_> = before
        .paragraphs
        .iter()
        .map(|p| plain_text(&p.text))
        .collect();
    let after_text: Vec<_> = after
        .paragraphs
        .iter()
        .map(|p| plain_text(&p.text))
        .collect();
    let (edits, alignment_limited) = sequence_alignment(&before_text, &after_text);
    let mut result = Comparison {
        alignment_limited,
        document_fields: [
            ("kind", before.kind != after.kind),
            (
                "include_title_page",
                before.include_title_page != after.include_title_page,
            ),
            (
                "title_page_formats",
                before.title_page.formats != after.title_page.formats,
            ),
            (
                "title_page_image",
                before.title_page.image != after.title_page.image,
            ),
        ]
        .into_iter()
        .filter_map(|(field, changed)| changed.then_some(field))
        .collect(),
        title_fields: TitleField::ALL
            .into_iter()
            .filter(|&field| before.title_page.text(field) != after.title_page.text(field))
            .collect(),
        ..Comparison::default()
    };

    let before_at = |index: usize| {
        (
            index,
            &before.paragraphs[index],
            before_text[index].as_str(),
        )
    };
    let after_at = |index: usize| (index, &after.paragraphs[index], after_text[index].as_str());
    let (mut i, mut j) = (0, 0);
    let record_gap = |result: &mut Comparison, i: usize, j: usize, removed: usize, added: usize| {
        for offset in 0..removed.max(added) {
            result.record(
                (offset < removed).then(|| before_at(i + offset)),
                (offset < added).then(|| after_at(j + offset)),
                include_text,
            );
        }
    };
    for edit in edits {
        if let SequenceEdit::Match(a, b) = edit {
            record_gap(&mut result, i, j, a - i, b - j);
            result.record(Some(before_at(a)), Some(after_at(b)), include_text);
            (i, j) = (a + 1, b + 1);
        }
    }
    record_gap(
        &mut result,
        i,
        j,
        before_text.len() - i,
        after_text.len() - j,
    );
    result.changed = result.added + result.removed + result.modified > 0
        || !result.document_fields.is_empty()
        || !result.title_fields.is_empty();
    result
}

pub(super) fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    if matches!(args, [help] if help == "--help" || help == "-h") {
        println!("{}", super::HELP);
        return Ok(());
    }
    let formats = formats();
    let mut mode = ImportProbeMode::Path;
    let mut before_mode = None;
    let mut after_mode = None;
    let mut include_text = false;
    let mut fail_on_diff = false;
    let mut paths = Vec::new();
    let mut args = args.iter().map(String::as_str);
    while let Some(arg) = args.next() {
        match arg {
            "--mode" => mode = parse_mode(args.next().ok_or("--mode requires an import mode")?)?,
            "--before-as" | "--after-as" => {
                let adapter = args.next().ok_or("Expected an adapter name")?;
                let explicit = Some(ImportProbeMode::Explicit(parse_adapter(adapter, &formats)?));
                if arg == "--before-as" {
                    before_mode = explicit;
                } else {
                    after_mode = explicit;
                }
            }
            "--include-text" => include_text = true,
            "--fail-on-diff" => fail_on_diff = true,
            "--" => {
                paths.extend(args);
                break;
            }
            flag if flag != "-" && flag.starts_with('-') => {
                return Err(format!("Unknown compare option '{flag}'").into());
            }
            path => paths.push(path),
        }
    }
    let [before_path, after_path] = paths.as_slice() else {
        return Err("import-debug compare requires two inputs".into());
    };
    if *before_path == "-" && *after_path == "-" {
        return Err("Use stdin only once per comparison".into());
    }
    let (before, before_document) = import_side(before_path, before_mode.unwrap_or(mode));
    let (after, after_document) = import_side(after_path, after_mode.unwrap_or(mode));
    let comparison = before_document
        .as_ref()
        .zip(after_document.as_ref())
        .map(|(a, b)| compare_documents(a, b, include_text));
    #[derive(Serialize)]
    struct Report<'a> {
        before: ImportSide<'a>,
        after: ImportSide<'a>,
        comparison: Option<Comparison>,
    }
    let differs = comparison.as_ref().is_some_and(|result| result.changed);
    let failed = comparison.is_none();
    print_json(&Report {
        before,
        after,
        comparison,
    })?;
    if failed {
        return Err("Both inputs must import successfully to compare them".into());
    }
    if fail_on_diff && differs {
        return Err("The imported documents differ".into());
    }
    Ok(())
}
