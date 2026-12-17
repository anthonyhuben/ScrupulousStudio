//! Shared, paginated view of the layout-independent story report.

use scrupulous_studio_doc::Document;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Section {
    #[default]
    Summary,
    Scenes,
    Characters,
    Issues,
}

pub fn report(
    document: &Document,
    section: Section,
    offset: usize,
    limit: usize,
) -> Result<Value, String> {
    if !(1..=100).contains(&limit) {
        return Err("Analysis limit must be between 1 and 100.".into());
    }
    let report = scrupulous_studio_analysis::story_report::analyze(document);
    let mut result =
        json!({"schema_version": 1, "title": document.title_page.title, "summary": report.summary});
    fn page<T: serde::Serialize>(
        items: &[T],
        offset: usize,
        limit: usize,
    ) -> (Value, usize, Option<usize>) {
        let start = offset.min(items.len());
        let end = start.saturating_add(limit).min(items.len());
        (
            json!(&items[start..end]),
            items.len(),
            (end < items.len()).then_some(end),
        )
    }
    let (name, items, total, next) = match section {
        Section::Summary => return Ok(result),
        Section::Scenes => {
            let (items, total, next) = page(&report.scenes, offset, limit);
            ("scenes", items, total, next)
        }
        Section::Characters => {
            let (items, total, next) = page(&report.characters, offset, limit);
            ("characters", items, total, next)
        }
        Section::Issues => {
            let (items, total, next) = page(&report.issues, offset, limit);
            ("issues", items, total, next)
        }
    };
    result[name] = items;
    result["offset"] = json!(offset);
    result["total_items"] = json!(total);
    result["next_offset"] = json!(next);
    Ok(result)
}

pub fn cli(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let input = args.first().ok_or("Usage: screenplay analyze INPUT [--section summary|scenes|characters|issues] [--offset N] [--limit 1..100]")?;
    let mut section = Section::Summary;
    let mut offset = 0;
    let mut limit = 50;
    let mut options = args[1..].iter();
    while let Some(option) = options.next() {
        let (name, value) = if let Some((name, value)) = option.split_once('=') {
            (name, value)
        } else {
            (
                option.as_str(),
                options
                    .next()
                    .ok_or("Missing analysis option value")?
                    .as_str(),
            )
        };
        match name {
            "--section" => {
                section =
                    match value {
                        "summary" => Section::Summary,
                        "scenes" => Section::Scenes,
                        "characters" => Section::Characters,
                        "issues" => Section::Issues,
                        _ => return Err(
                            "Unknown analysis section. Use summary, scenes, characters or issues."
                                .into(),
                        ),
                    }
            }
            "--offset" => offset = value.parse().map_err(|_| "Invalid analysis offset")?,
            "--limit" => limit = value.parse().map_err(|_| "Invalid analysis limit")?,
            _ => return Err(format!("Unknown analysis option '{name}'").into()),
        }
    }
    let document = crate::read_screenplay(std::path::Path::new(input))?;
    crate::print_json(&report(&document, section, offset, limit)?)
}

fn page_options(args: &[String], allow_match: bool) -> Result<(usize, usize, String), String> {
    let mut offset = 0;
    let mut limit = 50;
    let mut match_by = "heading".to_owned();
    let mut options = args.iter();
    while let Some(option) = options.next() {
        let (name, value) = if let Some((name, value)) = option.split_once('=') {
            (name, value)
        } else {
            (
                option.as_str(),
                options.next().ok_or("Missing option value")?.as_str(),
            )
        };
        match name {
            "--offset" => offset = value.parse().map_err(|_| "Invalid offset")?,
            "--limit" => limit = value.parse().map_err(|_| "Invalid limit")?,
            "--match-by" if allow_match && matches!(value, "heading" | "id") => {
                match_by = value.into()
            }
            _ => return Err(format!("Unknown or invalid option '{name}'")),
        }
    }
    Ok((offset, limit, match_by))
}

pub fn search_cli(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let input = args
        .first()
        .ok_or("Usage: screenplay search INPUT QUERY [--offset N] [--limit N]")?;
    let query = args.get(1).ok_or("Provide a quoted search query")?;
    let (offset, limit, _) = page_options(&args[2..], false)?;
    crate::print_json(&crate::mcp::search_file(
        std::path::Path::new(input),
        query,
        offset,
        limit,
    )?)
}

pub fn compare_cli(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let before = args.first().ok_or(
        "Usage: screenplay compare BEFORE AFTER [--match-by heading|id] [--offset N] [--limit N]",
    )?;
    let after = args.get(1).ok_or("Provide the revised screenplay path")?;
    let (offset, limit, match_by) = page_options(&args[2..], true)?;
    crate::print_json(&crate::mcp::compare_files(
        std::path::Path::new(before),
        std::path::Path::new(after),
        &match_by,
        offset,
        limit,
    )?)
}
