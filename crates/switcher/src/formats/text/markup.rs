use crate::{Error, Result};
use scrupulous_studio_doc::{
    Document, Element, Paragraph,
    markup::{directive, escaped},
};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::Read,
    path::Path,
};

pub(crate) use scrupulous_studio_doc::markup::is_print_directive as print_directive;

pub(crate) fn format_quote(paragraph: &mut Paragraph, long_form: bool) {
    paragraph.markup_quote = true;
    if long_form {
        paragraph.definition = Some("Block Quote".into());
    } else {
        paragraph.format_override = Some(scrupulous_studio_doc::ParagraphFormatOverride {
            left_indent_milli_inches: Some(1750),
            right_indent_milli_inches: Some(7250),
            ..Default::default()
        });
    }
}

pub(crate) fn expand_series(text: &str, next: &mut i64) -> String {
    let mut output = String::new();
    let mut copied = 0;
    for (start, _) in text.match_indices("{{") {
        if start < copied || escaped(text, start) {
            continue;
        }
        let Some(close) = text[start + 2..].find("}}") else {
            break;
        };
        let end = start + 4 + close;
        let Some((name, value)) = directive(&text[start..end]) else {
            continue;
        };
        if !name.eq_ignore_ascii_case("SERIES") {
            continue;
        }
        if !value.is_empty() {
            let Ok(starting) = value.parse() else {
                continue;
            };
            *next = starting;
        }
        output.push_str(&text[copied..start]);
        output.push_str(&next.to_string());
        *next = next.saturating_add(1);
        copied = end;
    }
    output.push_str(&text[copied..]);
    output
}

pub(crate) type References = HashMap<String, String>;

fn reference_key(label: &str) -> String {
    label
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub(crate) fn collect_reference(line: &str, references: &mut References) -> bool {
    let Some((label, url)) = line
        .trim()
        .strip_prefix('[')
        .and_then(|line| line.split_once("]:"))
    else {
        return false;
    };
    let url = url.trim();
    if label.is_empty() || label.starts_with(['^', '[']) || label.contains(']') || url.is_empty() {
        return false;
    }
    let destination = url
        .strip_prefix('<')
        .and_then(|url| url.split_once('>').map(|(url, _)| url))
        .or_else(|| url.split_whitespace().next())
        .unwrap_or_default();
    if destination.is_empty() {
        return false;
    }
    let mut balanced = 0i32;
    for ch in destination.chars() {
        match ch {
            '(' => balanced += 1,
            ')' => balanced -= 1,
            _ => {}
        }
        if balanced < 0 {
            break;
        }
    }
    if balanced != 0 {
        return false;
    }
    references
        .entry(reference_key(label))
        .or_insert_with(|| destination.to_owned());
    true
}

pub(crate) fn resolve_references(text: &str, references: &References) -> String {
    let mut output = String::new();
    let mut copied = 0;
    let mut open = None;
    let mut in_code = false;
    for (at, ch) in text.char_indices() {
        if at < copied || !matches!(ch, '[' | ']' | '\n' | '`') || escaped(text, at) {
            continue;
        }
        if ch == '`' {
            in_code = !in_code;
        }
        if in_code {
            continue;
        }
        if ch == '[' {
            open = Some(at);
        }
        if ch == '\n' {
            open = None;
        }
        if ch != ']' {
            continue;
        }
        let Some(start) = open.take() else { continue };
        let Some(reference) = text[at + 1..].strip_prefix('[') else {
            continue;
        };
        let Some((key, _)) = reference.split_once(']') else {
            continue;
        };
        let label = &text[start + 1..at];
        let key = if key.is_empty() { label } else { key };
        if let Some(url) = references.get(&reference_key(key)) {
            output.push_str(&text[copied..at + 1]);
            output.push('(');
            output.push_str(url);
            output.push(')');
            copied = at + 3 + reference.find(']').unwrap_or_default();
        }
    }
    output.push_str(&text[copied..]);
    output
}

pub(crate) fn set_include_directory(doc: &mut Document, path: &Path) {
    if doc.fountain.include_directory.is_none()
        && doc.paragraphs.iter().any(|p| {
            p.has_markup_directive()
                && directive(&p.text).is_some_and(|(name, _)| name.eq_ignore_ascii_case("INCLUDE"))
        })
        && let Ok(path) = std::path::absolute(path)
    {
        doc.fountain.include_directory = path.parent().map(Path::to_owned);
    }
}

pub(crate) fn prepare_print(doc: &mut Document) -> Result<()> {
    if !doc.paragraphs.iter().any(Paragraph::has_markup_directive) {
        return Ok(());
    }
    let mut remaining = scrupulous_studio_doc::MAX_FILE_BYTES;
    let directory = doc.fountain.include_directory.clone();
    let paragraphs = std::mem::take(&mut doc.paragraphs);
    doc.paragraphs = if doc.writer_preferences.markup.includes {
        expand_includes(
            doc,
            paragraphs,
            directory.as_deref(),
            &mut HashSet::new(),
            &mut remaining,
        )?
    } else {
        paragraphs
    };
    let mut headings = Vec::new();
    for (index, paragraph) in doc.paragraphs.iter().enumerate() {
        if let Some(level) = paragraph.markup_heading_level {
            let title = scrupulous_studio_doc::markup::heading(&paragraph.text)
                .map_or(paragraph.text.as_str(), |(_, title)| title);
            headings.push((index, level, title.to_owned()));
        }
    }
    let mut output = Vec::new();
    for (index, paragraph) in std::mem::take(&mut doc.paragraphs).into_iter().enumerate() {
        if paragraph.has_markup_directive()
            && let Some((name, filter)) = directive(&paragraph.text)
            && name.eq_ignore_ascii_case("TOC")
        {
            if !doc.writer_preferences.markup.table_of_contents {
                continue;
            }
            let levels: Vec<_> = filter
                .split_whitespace()
                .filter(|level| level.bytes().all(|b| b == b'#'))
                .map(str::len)
                .collect();
            for (_, level, title) in headings
                .iter()
                .skip(headings.partition_point(|(heading, _, _)| *heading <= index))
            {
                if filter.is_empty() || levels.contains(&usize::from(*level)) {
                    check_paragraph_limit(output.len())?;
                    remaining = remaining
                        .checked_sub(title.len())
                        .ok_or_else(|| Error::Invalid("Expanded markup exceeds 16 MiB".into()))?;
                    let mut entry = Paragraph::new(doc.allocate_id()?, Element::Action, title);
                    entry.format_override = Some(scrupulous_studio_doc::ParagraphFormatOverride {
                        first_indent_milli_inches: Some(i32::from(level.saturating_sub(1)) * 200),
                        space_before_centi_points: Some(0),
                        ..Default::default()
                    });
                    output.push(entry);
                }
            }
        } else {
            check_paragraph_limit(output.len())?;
            output.push(paragraph);
        }
    }
    doc.paragraphs = output;
    Ok(())
}

fn check_paragraph_limit(count: usize) -> Result<()> {
    if count >= scrupulous_studio_doc::MAX_PARAGRAPHS {
        return Err(Error::Invalid(
            "Expanded markup exceeds 50,000 paragraphs".into(),
        ));
    }
    Ok(())
}

fn expand_includes(
    doc: &mut Document,
    paragraphs: Vec<Paragraph>,
    directory: Option<&Path>,
    stack: &mut HashSet<std::path::PathBuf>,
    remaining: &mut usize,
) -> Result<Vec<Paragraph>> {
    let mut output = Vec::new();
    for paragraph in paragraphs {
        let include = paragraph
            .has_markup_directive()
            .then(|| directive(&paragraph.text))
            .flatten()
            .filter(|(name, _)| name.eq_ignore_ascii_case("INCLUDE"));
        let Some((_, file)) = include else {
            check_paragraph_limit(output.len())?;
            output.push(paragraph);
            continue;
        };
        let path = Path::new(file);
        let path = if file.is_empty() {
            return Err(Error::Invalid(
                "An INCLUDE directive requires a text file path".into(),
            ));
        } else if path.is_absolute() {
            path.to_owned()
        } else {
            directory
                .ok_or_else(|| {
                    Error::Invalid(format!(
                        "Relative include {file} requires a source file directory"
                    ))
                })?
                .join(path)
        };
        let path = path.canonicalize().map_err(|e| {
            Error::Invalid(format!("Could not open include {}: {e}", path.display()))
        })?;
        if stack.len() >= 32 || !stack.insert(path.clone()) {
            return Err(Error::Invalid(format!(
                "Recursive include or nesting limit at {}",
                path.display()
            )));
        }
        if !path.is_file() {
            return Err(Error::Invalid(format!(
                "Include must be a text file: {}",
                path.display()
            )));
        }
        let mut source = String::new();
        File::open(&path)
            .and_then(|file| file.take(*remaining as u64 + 1).read_to_string(&mut source))
            .map_err(|e| {
                Error::Invalid(format!(
                    "Could not read text include {}: {e}",
                    path.display()
                ))
            })?;
        *remaining = remaining
            .checked_sub(source.len())
            .ok_or_else(|| Error::Invalid("Included text exceeds 16 MiB".into()))?;
        let mut included = if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("fountain"))
        {
            crate::fountain::read(&source)?
        } else {
            crate::markdown::read_fragment(&source)?
        };
        for paragraph in &mut included.paragraphs {
            paragraph.id = doc.allocate_id()?;
            if paragraph
                .definition
                .as_ref()
                .is_some_and(|name| doc.element_definition(name).is_none())
            {
                paragraph.definition = None;
            }
        }
        for paragraph in expand_includes(doc, included.paragraphs, path.parent(), stack, remaining)?
        {
            check_paragraph_limit(output.len())?;
            output.push(paragraph);
        }
        stack.remove(&path);
    }
    Ok(output)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn markdown_and_fountain_prepare_the_same_markup_for_pdf() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("extra.md"), "Included words.").unwrap();
        let source = concat!(
            "{{HEADER: Draft | %# | %p/%pp}}\n",
            "{{FOOTER: %none}}\n",
            "{{PAGENUMBER: 3}}\n\n",
            "# Before the contents\n\n",
            "{{TOC: # ###}}\n\n",
            "## Excluded heading\n\n",
            "### Chapter {{SERIES: 7}}\n\n",
            "A +highlighted+ [reference][site] and _underlined_ text.\n\n",
            "===\n\n",
            "{{INCLUDE: extra.md}}\n\n",
            "# Chapter {{SERIES}}\n\n",
            "Last line.\n\n",
            "[site]: https://example.test/guide\n",
        );
        for extension in ["fountain", "md"] {
            let path = directory.path().join(format!("source.{extension}"));
            let mut document = crate::decode(&path, source.as_bytes()).unwrap();
            let options = crate::pdf::PdfExportOptions::default();
            assert!(
                document
                    .paragraphs
                    .iter()
                    .any(|p| p.text.contains("extra.md"))
            );
            assert!(
                document
                    .paragraphs
                    .iter()
                    .any(|p| p.text.contains("[reference](https://example.test/guide)"))
            );
            let preview = crate::pdf::preview_with_options(&document, &options).unwrap();
            assert_eq!(
                preview
                    .pages
                    .iter()
                    .map(|page| page.label.as_str())
                    .collect::<Vec<_>>(),
                ["3", "4"]
            );
            let header = preview.running_text(&preview.pages[0]);
            assert!(header.iter().any(|line| line.text == "3/2"));
            assert!(header.iter().any(|line| line.text == "Chapter 7"));
            assert!(
                preview.pages[0]
                    .lines
                    .iter()
                    .any(|line| line.text == "Chapter 8")
            );
            let highlighted = preview.pages[0]
                .lines
                .iter()
                .flat_map(|line| &line.runs)
                .any(|run| {
                    run.text == "highlighted" && run.style.is_some_and(|style| style.highlight)
                });
            assert!(highlighted);
            assert!(
                preview.pages[1]
                    .lines
                    .iter()
                    .any(|line| line.text == "Included words.")
            );
            let pdf = crate::pdf::write(&document).unwrap();
            assert!(pdf.starts_with(b"%PDF-"));

            let prefs = &mut document.writer_preferences.markup;
            prefs.includes = false;
            prefs.table_of_contents = false;
            prefs.highlight = false;
            prefs.links = false;
            prefs.running_text = false;
            let preview = crate::pdf::preview_with_options(&document, &options).unwrap();
            assert!(preview.running_text(&preview.pages[0]).is_empty());
            let text = preview
                .pages
                .iter()
                .flat_map(|page| &page.lines)
                .map(|line| line.text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            assert!(text.contains("+highlighted+"));
            assert!(text.contains("[reference](https://example.test/guide)"));
            assert!(!text.contains("Included words."));
        }
    }

    #[test]
    fn tables_and_term_lists_survive_round_trips() {
        let text = "| ONE | TWO |\n| --- | --- |\n| A \\| B | Some words |\n\nKey :: Value";
        for (read, write) in [
            (
                crate::markdown::read as fn(&str) -> Result<Document>,
                crate::markdown::write as fn(&Document) -> String,
            ),
            (crate::fountain::read, crate::fountain::write),
        ] {
            let document = read(text).unwrap();
            assert!(
                document
                    .paragraphs
                    .iter()
                    .all(|p| p.kind == Element::Action)
            );
            assert!(document.paragraphs[0].style.bold);
            let exported = write(&document);
            let reopened = read(&exported).unwrap();
            assert_eq!(
                reopened
                    .paragraphs
                    .iter()
                    .map(|p| &p.text)
                    .collect::<Vec<_>>(),
                document
                    .paragraphs
                    .iter()
                    .map(|p| &p.text)
                    .collect::<Vec<_>>()
            );
            let preview = crate::pdf::preview_with_options(&reopened, &Default::default()).unwrap();
            assert!(
                preview.pages[0]
                    .lines
                    .iter()
                    .any(|line| line.text == "Key  Value")
            );
        }
    }

    #[test]
    fn script_elements_use_the_same_grammar_in_markdown_and_full_fountain() {
        let source = concat!(
            "EXT. MEADOW - MORNING #{{SERIES: 3}}#\n\n",
            "@ŻONA\n(quietly)\nHello.\n\n",
            "MIRA ^\nGoodbye.\n\n",
            "DISSOLVE >\n\n",
            ".A forced heading #{{SERIES}}#\n\n",
            "!FAKE CUE\n\n",
            "~I can sing.\n\n",
            "> A quote\n\n",
            "> Centered <\n\n",
            "A note here. [[Check timing]]\n\n",
            "/* hidden */\n",
        );
        for read in [crate::markdown::read, crate::fountain::read] {
            let document = read(source).unwrap();
            let paragraphs = &document.paragraphs;
            assert_eq!(paragraphs[0].scene_number.as_deref(), Some("3"));
            assert_eq!(paragraphs[1].kind, Element::Character);
            assert_eq!(paragraphs[2].kind, Element::Parenthetical);
            assert_eq!(paragraphs[3].kind, Element::Dialogue);
            assert!(paragraphs[4].dual);
            assert_eq!(paragraphs[6].kind, Element::Transition);
            assert_eq!(paragraphs[7].scene_number.as_deref(), Some("4"));
            assert_eq!(paragraphs[8].kind, Element::Action);
            assert_eq!(paragraphs[9].kind, Element::Lyrics);
            assert!(paragraphs[10].markup_quote);
            assert_eq!(paragraphs[11].kind, Element::Centered);
            assert_eq!(document.notes[0].text, "Check timing");
            assert_eq!(document.fountain.boneyard[0].text.trim(), "hidden");
            assert!(crate::fountain::write(&document).contains("DISSOLVE >"));
        }
    }
}
