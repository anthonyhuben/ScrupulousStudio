//! An independent implementation of the public Fountain syntax (fountain.io/syntax).
use crate::{Error, Result};
use scrupulous_studio_doc::{
    Document, Element, FountainBoneyard, Note, Paragraph, TextStyle, TitleField,
};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::{collections::BTreeSet, ops::Range};
mod emphasis;
mod source;
mod writer;
pub use emphasis::selected_text;
pub(crate) use emphasis::{insertion_context, join_styles, selected_plain_text};
pub use scrupulous_studio_doc::emphasis::plain_text;
pub(crate) use scrupulous_studio_doc::emphasis::styled_runs;
pub(crate) use source::Annotation as MarkdownAnnotation;
use source::{Annotation, Line};
pub use writer::{
    FountainExportReport, write, write_fragment, write_simplified, write_with_report,
};
pub(crate) use writer::{
    write_comment, write_highland, write_note, write_simplified_with_emphasis, write_with_emphasis,
};

/// A Fountain producer that can be identified from syntax embedded in the text.
/// Most Fountain exporters deliberately emit interoperable text without naming
/// themselves, so Unknown is expected for otherwise standard Fountain files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FountainApplication {
    Beat,
    Highland,
    Obsidian,
    #[default]
    Unknown,
}

/// App-specific and standard features found during Fountain import.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FountainFeature {
    TitlePage,
    Sections,
    Synopses,
    SceneNumbers,
    DualDialogue,
    Notes,
    Boneyards,
    ForcedElements,
    PageBreaks,
    InlineFormatting,
    BeatMacros,
    BeatReferenceMacros,
    BeatDocumentSettings,
    HighlandPageDirectives,
    HighlandIncludes,
    HighlandImages,
    HighlandTermLists,
    HighlandHighlight,
    HighlandCode,
    ObsidianFrontmatter,
    ObsidianLinks,
    ObsidianMarginMarks,
    ObsidianTodos,
    ObsidianBoneyard,
}

/// Content-based app and feature detection accompanying a Fountain import.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FountainImportReport {
    pub application: FountainApplication,
    pub features: Vec<FountainFeature>,
    /// Features retained as text but not interpreted by the document model.
    pub limitations: Vec<String>,
}

/// A parsed Fountain document and its import report.
#[derive(Clone, Debug, PartialEq)]
pub struct FountainImportResult {
    pub document: Document,
    pub report: FountainImportReport,
}

const TITLE_PAGE_KEYS: &[&str] = &[
    "title",
    "credit",
    "author",
    "authors",
    "source",
    "draft date",
    "date",
    "contact",
    "info",
    // Common nonstandard keys also identify an opening title page.
    "copyright",
    "notes",
    "revision",
    "format",
    "font",
];

const MAPPED_TITLE_PAGE_KEYS: &[&str] = &[
    "title",
    "credit",
    "author",
    "authors",
    "source",
    "draft date",
    "date",
    "contact",
    "info",
];

fn title_field(line: &str) -> Option<(&str, &str)> {
    if line.starts_with([' ', '\t']) {
        return None;
    }
    let (key, value) = line.split_once(':')?;
    if value.starts_with(':') {
        return None;
    }
    let key = key.trim();
    let mut chars = key.chars();
    if !chars.next().is_some_and(char::is_alphabetic)
        || !chars.all(|ch| ch.is_alphanumeric() || matches!(ch, ' ' | '_' | '-'))
    {
        return None;
    }
    Some((key, value.trim()))
}

fn title_end(lines: &[Line<'_>], highland: bool) -> Option<usize> {
    let start = lines
        .iter()
        .position(|line| !(line.hidden() || highland && line.text.trim().is_empty()))?;
    if !highland
        && crate::text::smart::labeled_element(&lines[start].text).is_some()
        && crate::text::smart::has_labeled_structure(
            &lines
                .iter()
                .map(|line| line.text.as_ref())
                .collect::<Vec<_>>(),
        )
    {
        return None;
    }
    let mut known_key = false;
    let mut keys = 0;
    let mut indented = false;
    for (index, line) in lines.iter().enumerate().skip(start) {
        if line.hidden() {
            continue;
        }
        if let Some((key, _)) = title_field(&line.text) {
            keys += 1;
            known_key |= TITLE_PAGE_KEYS.contains(&key.to_lowercase().as_str());
        } else if keys > 0 && is_title_continuation(&line.text) {
            indented |= !line.text.trim().is_empty();
        } else {
            return (known_key || keys > 1 || indented).then_some(index);
        }
    }
    (known_key || keys > 1 || indented).then_some(lines.len())
}

fn is_title_continuation(line: &str) -> bool {
    line.starts_with('\t') || line.starts_with("   ")
}

fn fold_title<'a>(lines: &'a [Line<'_>]) -> Vec<(&'a str, String)> {
    let mut fields: Vec<(&str, String)> = Vec::new();
    for line in lines.iter().filter(|line| !line.hidden()) {
        if let Some((key, value)) = title_field(&line.text) {
            fields.push((key, unescape_body(value)));
        } else if is_title_continuation(&line.text)
            && let Some((_, value)) = fields.last_mut()
        {
            if !value.is_empty() {
                value.push('\n');
            }
            value.push_str(&unescape_body(line.text.trim()));
        }
    }
    fields
}

pub(crate) fn unmapped_title_page_lines(input: &str) -> String {
    let normalized = source::normalize(input);
    let lines = source::lines(&normalized);
    let mut output = String::new();
    if let Some(end) = title_end(&lines, true) {
        for line in lines[..end]
            .iter()
            .filter(|line| !line.hidden())
            .scan(false, |keep, line| {
                if let Some((key, _)) = title_field(&line.text) {
                    *keep = !MAPPED_TITLE_PAGE_KEYS.contains(&key.to_lowercase().as_str());
                }
                Some((*keep, &line.text))
            })
            .filter_map(|(keep, line)| keep.then_some(line))
        {
            output.push_str(line.trim_end_matches('\r'));
            output.push('\n');
        }
    }
    output
}

fn escape_body(text: &str) -> String {
    let text = text.replace("/*", "/\\*");
    let mut output = String::new();
    let mut copied = 0;
    for (start, _) in text.match_indices("[[") {
        if source::escaped(&text, start) || is_obsidian_note_marker(&text[start + 2..]) {
            continue;
        }
        output.push_str(&text[copied..start]);
        output.push_str("[\\[");
        copied = start + 2;
    }
    output.push_str(&text[copied..]);
    output
}

fn unescape_body(text: &str) -> String {
    text.replace("\\[[", "[[")
        .replace("[\\[", "[[")
        .replace("\\/\\*", "/*")
        .replace("/\\*", "/*")
}

pub(crate) fn scene(text: &str) -> bool {
    let upper = text.to_ascii_uppercase();
    [
        "INT", "EXT", "EST", "INT./EXT", "INT/EXT", "EXT/INT", "I/E", "E/I",
    ]
    .iter()
    .any(|prefix| {
        upper.strip_prefix(prefix).is_some_and(|rest| {
            rest.starts_with(['.', ' ', '\t']) && !rest.trim_matches(['.', ' ', '\t']).is_empty()
        })
    })
}

fn valid_scene_number(number: &str) -> bool {
    !number.is_empty()
        && number
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-'))
}

pub(crate) fn scene_suffix(text: &str) -> Option<(&str, &str)> {
    let (heading, number) = text.strip_suffix('#')?.rsplit_once('#')?;
    (!heading.is_empty() && !source::escaped(text, heading.len()) && valid_scene_number(number))
        .then_some((heading.trim_end(), number))
}

fn numbered_scene(text: &str) -> Option<(&str, &str)> {
    let (number, heading) = text.split_once(char::is_whitespace)?;
    let number = number.trim_end_matches('.');
    let heading = heading.trim_start();
    (valid_scene_number(number)
        && number.bytes().any(|byte| byte.is_ascii_digit())
        && scene(heading))
    .then_some((number, heading))
}

pub(crate) fn cue(mut name: &str) -> bool {
    while name.ends_with(')') {
        let mut depth = 0;
        let Some((open, _)) = name.char_indices().rev().find(|&(_, ch)| {
            if ch == ')' {
                depth += 1;
            } else if ch == '(' {
                depth -= 1;
                return depth == 0;
            }
            false
        }) else {
            return false;
        };
        name = name[..open].trim_end();
    }
    !crate::text::is_act_or_end_marker(name)
        && !crate::text::is_pronoun_speech_line(name)
        && !crate::text::is_screenplay_shot(name)
        && !crate::text::is_screenplay_transition(name)
        && !name.contains(['(', ')'])
        && name.chars().any(char::is_uppercase)
        && !name.chars().any(char::is_lowercase)
}

fn cue_caret(text: &str) -> Option<&str> {
    let prefix = text.strip_suffix('^')?;
    (!source::escaped(text, prefix.len())).then_some(prefix.trim_end())
}

pub(crate) fn forced_scene(line: &str) -> Option<&str> {
    let heading = line.strip_prefix('.')?;
    let starts_heading = heading.chars().next().is_some_and(char::is_alphanumeric)
        || heading.starts_with(['*', '_'])
            && plain_text(heading)
                .chars()
                .next()
                .is_some_and(char::is_alphanumeric);
    starts_heading.then_some(heading)
}

fn explicit(line: &str, highland: bool) -> Option<(Element, &str)> {
    let element = match line.as_bytes().first()? {
        b'!' if highland && is_image_reference(line) => (Element::Action, line),
        b'!' => (Element::Action, &line[1..]),
        b'.' => (Element::SceneHeading, forced_scene(line)?),
        b'@' if line.len() > 1 => (Element::Character, line[1..].trim_start()),
        b'>' => match line[1..].strip_suffix('<') {
            Some(text) if !source::escaped(line, line.len() - 1) => {
                (Element::Centered, text.trim())
            }
            _ if line.starts_with("> ") && !line[1..].trim().ends_with("TO:") => return None,
            _ => (Element::Transition, line[1..].trim()),
        },
        b'~' if !line.starts_with("~~") => (Element::Lyrics, &line[1..]),
        b'#' if scrupulous_studio_doc::markup::heading(line).is_some() || highland => {
            (Element::Section, line)
        }
        b'=' if line.len() >= 3 && line.bytes().all(|byte| byte == b'=') => {
            (Element::PageBreak, "")
        }
        b'=' if !line.starts_with("==") => (Element::Synopsis, line[1..].trim()),
        _ if line.ends_with('>') && !source::escaped(line, line.len() - 1) => {
            (Element::Transition, line[..line.len() - 1].trim_end())
        }
        _ => return None,
    };
    Some(element)
}

fn add(d: &mut Document, kind: Element, text: String) -> Result<()> {
    if d.paragraphs.len() == scrupulous_studio_doc::MAX_PARAGRAPHS {
        return Err(Error::Invalid(
            "Fountain input exceeds 50,000 screenplay elements".into(),
        ));
    }
    let id = d.allocate_id()?;
    d.paragraphs.push(Paragraph::new(id, kind, text));
    Ok(())
}

fn directive(line: &str) -> Option<(&str, &str)> {
    let inner = line.trim().strip_prefix("{{")?.strip_suffix("}}")?;
    inner
        .split_once(':')
        .map(|(name, value)| (name.trim(), value.trim()))
}

fn is_highland_directive(line: &str) -> bool {
    directive(line).is_some_and(|(name, _)| {
        matches!(
            name.to_ascii_uppercase().as_str(),
            "HEADER" | "FOOTER" | "PAGENUMBER"
        )
    })
}

fn beat_macro_features(lines: &[Line<'_>]) -> (bool, bool, bool) {
    let mut any = false;
    let mut references = false;
    let mut serial_page = false;
    for line in lines.iter().filter(|line| !line.hidden()) {
        let mut rest = line.text.as_ref();
        while let Some(start) = rest.find("{{") {
            let after_open = &rest[start + 2..];
            let Some(end) = after_open.find("}}") else {
                break;
            };
            if !source::escaped(rest, start) {
                let body = after_open[..end].trim();
                let lower = body.to_ascii_lowercase();
                if !body.is_empty()
                    && !body.contains(':')
                    && !matches!(lower.as_str(), "series" | "toc")
                {
                    any = true;
                }
                references |= lower == "references" || lower.starts_with("ref ");
                serial_page |= lower.starts_with("serial page") && lower.contains('=');
            }
            rest = &after_open[end + 2..];
        }
    }
    (any, references, serial_page)
}

fn json_object_in(text: &str) -> bool {
    let text = text.trim();
    if serde_json::from_str::<serde_json::Value>(text).is_ok_and(|value| value.is_object()) {
        return true;
    }
    let Some(start) = text.find('{') else {
        return false;
    };
    let Some(end) = text.rfind('}') else {
        return false;
    };
    start < end
        && serde_json::from_str::<serde_json::Value>(&text[start..=end])
            .is_ok_and(|value| value.is_object())
}

/// Beat appends its document settings as a JSON block at EOF. Fountain boneyards
/// keep that otherwise nonstandard data invisible to other Fountain readers.
fn has_trailing_beat_settings(source: &str) -> bool {
    let source = source.trim_end();
    let Some(before_close) = source.strip_suffix("*/") else {
        return false;
    };
    let Some(start) = before_close.rfind("/*") else {
        return false;
    };
    json_object_in(&before_close[start + 2..])
}

fn has_highland_include(line: &str) -> bool {
    directive(line).is_some_and(|(name, _)| name.eq_ignore_ascii_case("INCLUDE"))
}

fn has_highland_highlight(text: &str) -> bool {
    let mut pluses = text.match_indices('+').map(|(index, _)| index);
    while let Some(start) = pluses.next()
        && let Some(end) = pluses.next()
        && end > start + 1
        && !text[start + 1..end].trim().is_empty()
        && !text[start + 1..end]
            .chars()
            .next()
            .is_some_and(char::is_whitespace)
        && !text[start + 1..end]
            .chars()
            .next_back()
            .is_some_and(char::is_whitespace)
    {
        return true;
    }
    false
}

fn obsidian_frontmatter(source: &str) -> Option<(&str, &str)> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut lines = source.split_inclusive('\n');
    let first = lines.next()?;
    if first.trim_end_matches(['\r', '\n']).trim() != "---" {
        return None;
    }
    let mut offset = first.len();
    let mut is_fountain_script = false;
    let mut in_fountain_property = false;
    for line in lines {
        let content = line.trim_end_matches(['\r', '\n']).trim();
        if content == "---" {
            return is_fountain_script
                .then_some((&source[..offset], &source[offset + line.len()..]));
        }
        let lower = content.to_ascii_lowercase();
        if lower.starts_with("cssclasses:") || lower.starts_with("tags:") {
            in_fountain_property = true;
            is_fountain_script |= lower.contains("fountain");
        } else if in_fountain_property && content.starts_with('-') {
            is_fountain_script |= lower.contains("fountain");
        } else {
            in_fountain_property = false;
        }
        is_fountain_script |= lower == "script: true";
        offset += line.len();
    }
    None
}

fn has_obsidian_boneyard(source: &str) -> bool {
    source
        .lines()
        .any(|line| line.trim().eq_ignore_ascii_case("# boneyard"))
}

pub(super) fn is_obsidian_note_marker(body: &str) -> bool {
    body.contains("]]")
        && (body.starts_with(['>', '@'])
            || body
                .get(..5)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("todo:")))
}

fn split_obsidian_boneyard(source: &str) -> Option<(&str, &str)> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut offset = 0;
    for line in source.split_inclusive('\n') {
        if line
            .trim_end_matches(['\r', '\n'])
            .trim()
            .eq_ignore_ascii_case("# boneyard")
        {
            let after_heading = offset + line.len();
            return Some((&source[..after_heading], &source[after_heading..]));
        }
        offset += line.len();
    }
    None
}

/// Keep Obsidian's Fountain extensions inline instead of consuming them as notes.
fn escape_obsidian_notes(source: &str) -> Cow<'_, str> {
    let mut output = String::new();
    let mut copied = 0;
    for (start, _) in source.match_indices("[[") {
        if source::escaped(source, start) {
            continue;
        }
        let body = &source[start + 2..];
        if is_obsidian_note_marker(body) {
            output.push_str(&source[copied..start]);
            output.push('\\');
            output.push_str("[[");
            copied = start + 2;
        }
    }
    if copied == 0 {
        Cow::Borrowed(source)
    } else {
        output.push_str(&source[copied..]);
        Cow::Owned(output)
    }
}

/// Detect producer fingerprints and Fountain syntax before import.
///
/// A standard Fountain export that does not embed a producer fingerprint reports
/// Unknown, even when the application that created it is known to support Fountain.
pub fn detect_import(source: &str) -> FountainImportReport {
    if source.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
        return FountainImportReport::default();
    }
    let source = source.trim_start_matches('\u{feff}');
    let normalized = source::normalize(source);
    let lines = source::lines(&normalized);
    let beat_json = has_trailing_beat_settings(source);
    let (beat_macros, beat_references, beat_serial_page) = beat_macro_features(&lines);
    let obsidian_yaml = obsidian_frontmatter(source).is_some();
    let obsidian_boneyard = has_obsidian_boneyard(source);
    let mut report = FountainImportReport::default();
    let mut add_feature = |feature| {
        if !report.features.contains(&feature) {
            report.features.push(feature);
        }
    };

    if obsidian_yaml {
        add_feature(FountainFeature::ObsidianFrontmatter);
    }
    if obsidian_boneyard {
        add_feature(FountainFeature::ObsidianBoneyard);
    }
    if title_end(&lines, true).is_some() {
        add_feature(FountainFeature::TitlePage);
    }
    for line in &lines {
        let text = line.text.trim();
        if line
            .annotations
            .iter()
            .any(|annotation| matches!(annotation, Annotation::Note(_)))
        {
            add_feature(FountainFeature::Notes);
        }
        for annotation in &line.annotations {
            let Annotation::Note(raw) = annotation else {
                continue;
            };
            let note = raw.trim();
            if note.starts_with('>') {
                add_feature(FountainFeature::ObsidianLinks);
            } else if note.starts_with('@') {
                add_feature(FountainFeature::ObsidianMarginMarks);
            } else if note
                .get(..5)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("todo:"))
            {
                add_feature(FountainFeature::ObsidianTodos);
            }
        }
        if line
            .annotations
            .iter()
            .any(|annotation| matches!(annotation, Annotation::Boneyard(_)))
        {
            add_feature(FountainFeature::Boneyards);
        }
        if line.hidden() {
            continue;
        }
        if text.starts_with('#')
            && text
                .as_bytes()
                .get(text.bytes().take_while(|byte| *byte == b'#').count())
                .is_some_and(u8::is_ascii_whitespace)
        {
            add_feature(FountainFeature::Sections);
        }
        if text.starts_with('=') && text.as_bytes().get(1).is_some_and(u8::is_ascii_whitespace) {
            add_feature(FountainFeature::Synopses);
        }
        if text.len() >= 3 && text.bytes().all(|byte| byte == b'=') {
            add_feature(FountainFeature::PageBreaks);
        }
        if scene_suffix(text).is_some() || numbered_scene(text).is_some() {
            add_feature(FountainFeature::SceneNumbers);
        }
        if cue_caret(text).is_some() {
            add_feature(FountainFeature::DualDialogue);
        }
        if explicit(text, false).is_some() {
            add_feature(FountainFeature::ForcedElements);
        }
        if styled_runs(text, TextStyle::default())
            .iter()
            .any(|(_, style)| *style != TextStyle::default())
        {
            add_feature(FountainFeature::InlineFormatting);
        }
        if is_highland_directive(text) {
            add_feature(FountainFeature::HighlandPageDirectives);
        }
        if has_highland_include(text) {
            add_feature(FountainFeature::HighlandIncludes);
        }
        if is_image_reference(text) {
            add_feature(FountainFeature::HighlandImages);
        }
        if text.contains(" :: ") {
            add_feature(FountainFeature::HighlandTermLists);
        }
        if has_highland_highlight(text) {
            add_feature(FountainFeature::HighlandHighlight);
        }
        if text.contains('`') {
            add_feature(FountainFeature::HighlandCode);
        }
    }
    if beat_macros {
        add_feature(FountainFeature::BeatMacros);
    }
    if beat_references {
        add_feature(FountainFeature::BeatReferenceMacros);
    }
    if beat_json {
        add_feature(FountainFeature::BeatDocumentSettings);
        add_feature(FountainFeature::Boneyards);
    }

    report.application = if beat_json || beat_macros || beat_references || beat_serial_page {
        FountainApplication::Beat
    } else if report
        .features
        .contains(&FountainFeature::HighlandPageDirectives)
        || report.features.contains(&FountainFeature::HighlandIncludes)
    {
        FountainApplication::Highland
    } else if report.features.iter().any(|feature| {
        matches!(
            feature,
            FountainFeature::ObsidianFrontmatter
                | FountainFeature::ObsidianLinks
                | FountainFeature::ObsidianMarginMarks
                | FountainFeature::ObsidianTodos
                | FountainFeature::ObsidianBoneyard
        )
    }) {
        FountainApplication::Obsidian
    } else {
        FountainApplication::Unknown
    };

    if beat_macros || beat_references || beat_serial_page {
        report.limitations.push(
            "Beat macros are preserved literally; reference and serial-page macros are not evaluated during import.".into(),
        );
    }
    if report.features.contains(&FountainFeature::HighlandImages) {
        report.limitations.push(
            "Highland image references are retained as text; standalone Fountain imports do not embed or display their referenced assets.".into(),
        );
    }
    if report
        .features
        .contains(&FountainFeature::HighlandTermLists)
    {
        report.limitations.push(
            "Highland term lists are preserved as text because the document model has no term-list element.".into(),
        );
    }
    if report.features.contains(&FountainFeature::HighlandCode) {
        report
            .limitations
            .push("Highland code markers are preserved in the source text.".into());
    }
    if report
        .features
        .contains(&FountainFeature::BeatDocumentSettings)
    {
        report.limitations.push(
            "Beat document settings are retained in hidden boneyard text; Beat-specific settings are not applied to the document.".into(),
        );
    }
    if report.features.iter().any(|feature| {
        matches!(
            feature,
            FountainFeature::ObsidianLinks
                | FountainFeature::ObsidianMarginMarks
                | FountainFeature::ObsidianTodos
        )
    }) {
        report.limitations.push(
            "Obsidian links, margin marks, and TODOs remain inline as Fountain text; Scrupulous does not resolve vault links or show Obsidian margin markers.".into(),
        );
    }
    report
}

/// Import Fountain and return the producer/feature report alongside the document.
pub fn read_with_report(source: &str) -> Result<FountainImportResult> {
    if source.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
        return Err(Error::Invalid("Fountain input exceeds 16 MiB".into()));
    }
    let report = detect_import(source);
    let mut screenplay = source;
    if report
        .features
        .contains(&FountainFeature::ObsidianFrontmatter)
        && let Some((_, body)) = obsidian_frontmatter(screenplay)
    {
        screenplay = body;
    }
    let mut hidden_boneyard = None;
    if report.features.contains(&FountainFeature::ObsidianBoneyard)
        && let Some((prefix, body)) = split_obsidian_boneyard(screenplay)
    {
        screenplay = prefix;
        if !body.trim().is_empty() {
            hidden_boneyard = Some(body.to_owned());
        }
    }
    let has_obsidian_notes = report.features.iter().any(|feature| {
        matches!(
            feature,
            FountainFeature::ObsidianLinks
                | FountainFeature::ObsidianMarginMarks
                | FountainFeature::ObsidianTodos
        )
    });
    let screenplay = if has_obsidian_notes {
        escape_obsidian_notes(screenplay)
    } else {
        Cow::Borrowed(screenplay)
    };
    let highland = report.features.contains(&FountainFeature::HighlandImages);
    let mut document = read_with_dialect(&screenplay, highland, None)?;
    if let Some(text) = hidden_boneyard {
        document.fountain.boneyard.push(FountainBoneyard {
            after: document.paragraphs.last().map(|paragraph| paragraph.id),
            text,
        });
        document.validate()?;
    }
    Ok(FountainImportResult { document, report })
}

pub fn read(source: &str) -> Result<Document> {
    Ok(read_with_report(source)?.document)
}

pub(crate) fn read_highland(source: &str) -> Result<Document> {
    read_with_dialect(source, true, None)
}

pub(crate) struct HighlandTextSpan {
    pub paragraph: scrupulous_studio_doc::Id,
    pub source: Range<usize>,
    pub offset: usize,
}

/// Maps exact visible text spans into Fountain's LF-normalized source.
pub(crate) fn read_highland_located(source: &str) -> Result<(Document, Vec<HighlandTextSpan>)> {
    let mut spans = Vec::new();
    let document = read_with_dialect(source, true, Some(&mut spans))?;
    Ok((document, spans))
}

fn read_with_dialect(
    input: &str,
    highland: bool,
    mut spans: Option<&mut Vec<HighlandTextSpan>>,
) -> Result<Document> {
    if input.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
        return Err(Error::Invalid("Fountain input exceeds 16 MiB".into()));
    }
    let recovered = if !highland && spans.is_none() {
        crate::screenplay_recovery::recovered_text(input)
    } else {
        Cow::Borrowed(input)
    };
    let normalized = source::normalize(&recovered);
    let mut lines = source::lines(&normalized);
    let mut references = crate::markup::References::new();
    let mut definitions = BTreeSet::new();
    let mut series = 1;
    for (index, line) in lines.iter_mut().enumerate() {
        if crate::markup::collect_reference(&line.text, &mut references) {
            definitions.insert(index);
        } else if line.text.contains("{{") && line.text.to_ascii_uppercase().contains("{{SERIES") {
            line.text = Cow::Owned(crate::markup::expand_series(&line.text, &mut series));
        }
    }
    let mut table_rows = BTreeSet::new();
    let mut table_headers = BTreeSet::new();
    if spans.is_none() {
        let text: Vec<_> = lines.iter().map(|line| line.text.as_ref()).collect();
        let mut normalized_tables = Vec::new();
        let mut index = 0;
        while index < text.len() {
            if text[index].trim_start().starts_with('|')
                && let Some((end, rows)) = crate::markdown::parse_table(&text, index)
            {
                table_rows.extend(index..end);
                table_headers.insert(index);
                normalized_tables.extend((index..end).zip(rows));
                index = end;
            } else {
                index += 1;
            }
        }
        for (index, row) in normalized_tables {
            lines[index].text = Cow::Owned(row);
        }
    }
    let mut d = Document {
        paragraphs: Vec::new(),
        next_id: 1,
        ..Document::default()
    };
    let mut pending_notes = Vec::new();
    let mut explicit_types = BTreeSet::new();
    let mut i = 0;
    let mut blanks = 0;
    if let Some(end) = title_end(&lines, highland) {
        d.title_page = Default::default();
        d.include_title_page = true;
        for (key, value) in fold_title(&lines[..end]) {
            let normalized_key = key.to_lowercase();
            if MAPPED_TITLE_PAGE_KEYS.contains(&normalized_key.as_str()) {
                for line in value.split('\n') {
                    set_title(&mut d, &normalized_key, line);
                }
            } else if !highland {
                d.fountain.extra_title_fields.push((key.to_owned(), value));
            }
        }
        for line in &lines[..end] {
            attach_annotations(&mut d, &line.annotations, &mut pending_notes)?;
        }
        read_title_styles(&mut d, highland);
        i = end;
        if let Some(separator) = lines.get(end).filter(|line| line.text.trim().is_empty()) {
            i += 1;
            blanks = separator.count - 1;
        }
    }

    // Bound lookahead to the next visible line so annotations have no effect on typography.
    let mut next_visible = vec![lines.len(); lines.len() + 1];
    for (index, line) in lines.iter().enumerate().rev() {
        next_visible[index] = if line.hidden()
            || definitions.contains(&index)
            || crate::markup::print_directive(&line.text)
        {
            next_visible[index + 1]
        } else {
            index
        };
    }
    // AI drafts sometimes use screenplay labels or title-case speaker names.
    // Keep located Highland text untouched so its source offsets remain valid.
    let smart_lines = lines
        .iter()
        .map(|line| line.text.trim())
        .collect::<Vec<_>>();
    let smart_labels = !highland && crate::text::smart::has_labeled_structure(&smart_lines);
    let smart_scenes = !highland
        && (smart_lines.iter().any(|line| scene(line))
            || crate::text::smart::context::has_scene_context(&smart_lines));
    let smart_cues = if !highland {
        let mixed = crate::text::smart::mixed_case_cues(&smart_lines);
        let contextual = crate::text::smart::context::cue_mask(&smart_lines, smart_scenes);
        mixed.iter().zip(contextual).map(|(a, b)| *a || b).collect()
    } else {
        vec![false; lines.len()]
    };
    let mut speech = false;
    let mut annotation_after_blank = false;
    let mut leading_directive = false;
    while let Some(line) = lines.get(i) {
        let raw = line.text.as_ref();
        let trimmed = raw.trim();
        if definitions.contains(&i) {
            i += 1;
            continue;
        }
        if line.hidden() {
            attach_annotations(&mut d, &line.annotations, &mut pending_notes)?;
            annotation_after_blank |= blanks > 0;
            i += 1;
            continue;
        }
        if source::blank(raw) {
            speech = false;
            let skip_separator = std::mem::take(&mut annotation_after_blank)
                | std::mem::take(&mut leading_directive);
            blanks += line.count - usize::from(skip_separator);
            i += 1;
            continue;
        }
        annotation_after_blank = false;
        if crate::markup::print_directive(trimmed) {
            if d.paragraphs.is_empty()
                && crate::highland::apply_directive(&mut d.header_footer, trimmed)
            {
                leading_directive = true;
                i += 1;
                continue;
            }
            add(&mut d, Element::Action, trimmed.to_owned())?;
            if let Some(p) = d.paragraphs.last_mut() {
                p.markup_directive = true;
                explicit_types.insert(p.id);
            }
            speech = false;
            blanks = 1;
            i += 1;
            continue;
        }
        leading_directive = false;
        let at_boundary = blanks > 0 || d.paragraphs.is_empty();
        if !highland {
            for _ in 0..blanks.saturating_sub(usize::from(!d.paragraphs.is_empty())) {
                add(&mut d, Element::Action, String::new())?;
            }
        }
        blanks = 0;
        if raw == "  " {
            if speech {
                push_text(&mut d, Element::Dialogue, "", !at_boundary)?;
            } else if let Some(p) = d
                .paragraphs
                .last_mut()
                .filter(|p| p.kind == Element::Action)
                && !at_boundary
            {
                p.text.push('\n');
            } else if !highland {
                add(&mut d, Element::Action, String::new())?;
            }
            attach_annotations(&mut d, &line.annotations, &mut pending_notes)?;
            i += 1;
            continue;
        }

        let next = lines
            .get(next_visible[i + 1])
            .map(|line| line.text.as_ref());
        let next_blank = next.is_none_or(source::blank);
        let next_outline = next.is_some_and(|line| line.trim_start().starts_with(['#', '=']));
        let classifier_text = plain_text(trimmed);
        let classifier = classifier_text.trim();
        let natural_scene = scene(classifier)
            || numbered_scene(classifier).is_some()
            || (smart_scenes && crate::text::smart::context::bare_scene_heading(classifier));
        let next_starts_scene = next.is_some_and(|line| {
            let line = line.trim();
            scene(line) || forced_scene(line).is_some()
        });
        let mut consumed = i;
        let mut forced = false;
        let mut quote = false;
        let smart_label = smart_labels && crate::text::smart::labeled_element(trimmed).is_some();
        let (kind, text) = if smart_label {
            (Element::Action, trimmed.to_owned())
        } else if let Some((kind, value)) = explicit(
            if trimmed.starts_with('!') && !highland {
                raw.trim_start()
            } else {
                trimmed
            },
            highland,
        ) {
            forced = true;
            (kind, value.to_owned())
        } else if table_rows.contains(&i) {
            forced = true;
            (Element::Action, raw.to_owned())
        } else if natural_scene && !speech {
            (Element::SceneHeading, trimmed.to_owned())
        } else if !highland
            && !speech
            && raw == raw.trim_end()
            && crate::text::is_screenplay_transition(trimmed)
        {
            (Element::Transition, trimmed.to_owned())
        } else if !speech
            && !highland
            && (crate::text::is_screenplay_shot(trimmed)
                || (smart_scenes && crate::text::smart::context::is_shot(trimmed, true)))
        {
            (Element::Shot, trimmed.to_owned())
        } else if let Some(content) = trimmed.strip_prefix("> ") {
            quote = true;
            forced = true;
            (Element::Action, content.trim_start().to_owned())
        } else if speech {
            if !highland
                && !trimmed.starts_with(['(', '['])
                && crate::text::smart::context::delivery_direction(trimmed)
                && next.is_some_and(crate::text::smart::context::speech_evidence)
            {
                (Element::Parenthetical, trimmed.to_owned())
            } else if trimmed.starts_with('(')
                && let Some(end) = parenthetical_end(&lines, i)
            {
                consumed = end;
                let text = lines[i..=end]
                    .iter()
                    .filter(|line| !line.hidden())
                    .map(|line| line.text.trim())
                    .collect::<Vec<_>>()
                    .join("\n");
                (Element::Parenthetical, text)
            } else {
                (Element::Dialogue, raw.trim_start().to_owned())
            }
        } else if highland
            && at_boundary
            && classifier.starts_with("CUT TO: ")
            && classifier.chars().any(char::is_uppercase)
            && !classifier.chars().any(char::is_lowercase)
        {
            (Element::Transition, trimmed.to_owned())
        } else if at_boundary
            && (next_blank || next_starts_scene || next_outline)
            && ((classifier.ends_with("TO:") && (highland || raw == raw.trim_end()))
                || matches!(
                    classifier,
                    "FADE IN:"
                        | "FADE OUT:"
                        | "FADE OUT."
                        | "FADE TO BLACK."
                        | "FADE TO TITLE."
                        | "CUT TO BLACK."
                        | "SMASH CUT TO BLACK."
                ))
            && (cue(classifier) || (highland && crate::text::is_screenplay_transition(classifier)))
        {
            (Element::Transition, trimmed.to_owned())
        } else if at_boundary
            && (smart_cues[i]
                || (next.is_some_and(|next| {
                    !source::blank(next)
                        && explicit(next.trim(), highland)
                            .is_none_or(|(kind, _)| kind == Element::Lyrics)
                }) && cue(cue_caret(classifier).unwrap_or(classifier))))
        {
            (Element::Character, trimmed.to_owned())
        } else {
            (Element::Action, raw.to_owned())
        };

        let mut dual = false;
        let mut number = None;
        let mut text = text;
        if kind == Element::Character {
            // A copied right-hand cue may have its left-hand partner outside
            // the fragment. Keep the flag so the layout can pair it after paste.
            if let Some(name) = cue_caret(&text).filter(|name| !name.is_empty()) {
                dual = true;
                text.truncate(name.len());
            }
            text = text.replace("\\^", "^");
        } else if kind == Element::SceneHeading {
            if let Some((heading, scene_number)) = scene_suffix(&text) {
                number = Some(scene_number.to_owned());
                text.truncate(heading.len());
            } else if !forced && let Some((scene_number, heading)) = numbered_scene(&text) {
                number = Some(scene_number.to_owned());
                text = heading.to_owned();
            }
            text = text.replace("\\#", "#");
        } else if kind == Element::Dialogue {
            if let Some(value) = text.strip_suffix("\\>") {
                text = format!("{value}>");
            }
            if let Some(literal) = text.strip_prefix('\\')
                && literal.starts_with(['!', '.', '@', '>', '~', '#', '=', '('])
            {
                text = literal.to_owned();
            }
        } else if kind == Element::Transition {
            if text.ends_with("\\<") {
                text.truncate(text.len() - 2);
                text.push('<');
            }
        }
        text = unescape_body(&crate::markup::resolve_references(&text, &references));
        if !highland && kind == Element::Action {
            text = text.replace('\t', "    ");
        }
        if kind == Element::Synopsis
            && !at_boundary
            && let Some(scene) = d
                .paragraphs
                .last_mut()
                .filter(|p| p.kind == Element::SceneHeading)
        {
            append_line(&mut scene.synopsis, &text);
        } else {
            let markup_row = |line: &str| {
                crate::markdown::list_item(line).is_some()
                    || line.contains(" :: ")
                    || line.starts_with('|')
            };
            let join = !at_boundary
                && !quote
                && !smart_label
                && !markup_row(trimmed)
                && d.paragraphs
                    .last()
                    .is_none_or(|p| !p.markup_quote && !markup_row(&p.text))
                && matches!(
                    kind,
                    Element::Action | Element::Dialogue | Element::Centered | Element::Lyrics
                );
            let preceding_chars = if spans.is_some() && join {
                d.paragraphs
                    .last()
                    .filter(|p| p.kind == kind)
                    .map_or(0, |p| p.text.len() + 1)
            } else {
                0
            };
            push_text(&mut d, kind, &text, join)?;
            if let Some(p) = d.paragraphs.last_mut() {
                p.scene_number = number;
                p.dual = dual;
                if table_headers.contains(&i) {
                    p.style.bold = true;
                    p.style_override = true;
                }
                if kind == Element::Section {
                    p.markup_heading_level =
                        scrupulous_studio_doc::markup::heading(&text).map(|(level, _)| level);
                }
                if quote {
                    crate::markup::format_quote(p, false);
                } else if kind == Element::Transition && forced && trimmed.ends_with('>') {
                    p.format_override = Some(scrupulous_studio_doc::ParagraphFormatOverride {
                        uppercase: Some(false),
                        ..Default::default()
                    });
                }
                let literal_transition = !highland
                    && kind == Element::Action
                    && classifier.ends_with("TO:")
                    && raw != raw.trim_end();
                if forced || literal_transition {
                    explicit_types.insert(p.id);
                }
                if let Some(spans) = spans.as_deref_mut()
                    && i == consumed
                    && !text.is_empty()
                    && let Cow::Borrowed(raw) = &line.text
                    && let Some(start) =
                        (raw.as_ptr() as usize).checked_sub(normalized.as_ptr() as usize)
                    && let Some(offset) = raw.find(&text)
                {
                    let start = start + offset;
                    spans.push(HighlandTextSpan {
                        paragraph: p.id,
                        source: start..start + text.len(),
                        offset: preceding_chars,
                    });
                }
            }
            attach_pending_notes(&mut d, &mut pending_notes)?;
        }
        for line in &lines[i..=consumed] {
            attach_annotations(&mut d, &line.annotations, &mut pending_notes)?;
        }
        speech = matches!(
            kind,
            Element::Character | Element::Parenthetical | Element::Dialogue
        ) || kind == Element::Lyrics && speech;
        i = consumed + 1;
    }

    if !highland {
        for _ in 0..blanks.saturating_sub(usize::from(!d.paragraphs.is_empty())) {
            add(&mut d, Element::Action, String::new())?;
        }
    }
    if d.paragraphs.is_empty() {
        add(&mut d, Element::Action, String::new())?;
    }
    attach_pending_notes(&mut d, &mut pending_notes)?;
    d.show_scene_numbers = d.paragraphs.iter().any(|p| p.scene_number.is_some());
    if highland {
        // Highland keeps source offsets for its annotations. Do not strip labels
        // from any paragraph whose text may be mapped back to the source.
        explicit_types.extend(
            d.paragraphs
                .iter()
                .filter(|p| {
                    p.text
                        .lines()
                        .any(|line| crate::text::smart::labeled_element(line).is_some())
                })
                .map(|p| p.id),
        );
    }
    crate::text::classify_imported_screenplay_preserving(&mut d, &explicit_types);
    d.validate()?;
    Ok(d)
}

fn push_text(d: &mut Document, kind: Element, text: &str, join: bool) -> Result<()> {
    if join && let Some(p) = d.paragraphs.last_mut().filter(|p| p.kind == kind) {
        p.text.push('\n');
        p.text.push_str(text);
        Ok(())
    } else {
        add(d, kind, text.to_owned())
    }
}

pub(crate) fn markdown_annotations(text: &str) -> (String, Vec<MarkdownAnnotation<'_>>) {
    let lines = source::lines(text);
    let visible = lines
        .iter()
        .map(|line| line.text.as_ref())
        .collect::<Vec<_>>()
        .join("\n");
    (
        visible,
        lines
            .into_iter()
            .flat_map(|line| line.annotations)
            .collect(),
    )
}

pub(crate) fn attach_annotations(
    d: &mut Document,
    annotations: &[Annotation<'_>],
    pending: &mut Vec<(String, bool)>,
) -> Result<()> {
    for annotation in annotations {
        match annotation {
            Annotation::Note(raw) => {
                let text = source::note_text(raw);
                let (text, resolved) = if let Some(text) = text.strip_prefix("[Resolved] ") {
                    (text.to_owned(), true)
                } else {
                    (text, false)
                };
                pending.push((text, resolved));
                attach_pending_notes(d, pending)?;
            }
            Annotation::Boneyard(text) => d.fountain.boneyard.push(FountainBoneyard {
                after: d.paragraphs.last().map(|p| p.id),
                text: (*text).to_owned(),
            }),
        }
    }
    Ok(())
}

pub(crate) fn attach_pending_notes(
    d: &mut Document,
    pending: &mut Vec<(String, bool)>,
) -> Result<()> {
    if let Some(paragraph) = d.paragraphs.last().map(|p| p.id) {
        for (text, resolved) in pending.drain(..) {
            let id = d.allocate_id()?;
            d.notes.push(Note {
                id,
                paragraph,
                text,
                resolved,
            });
        }
    }
    Ok(())
}

fn is_image_reference(line: &str) -> bool {
    line.starts_with("![") && line.contains("](") && line.ends_with(')')
}

fn read_title_styles(doc: &mut Document, highland: bool) {
    for field in TitleField::ALL {
        let text = doc.title_page.text(field);
        if text.is_empty() || text.len() > 8192 {
            continue;
        }
        let runs = styled_runs(text, TextStyle::default());
        let mut visible_styles = runs.iter().filter(|(text, _)| !text.trim().is_empty());
        let style = visible_styles
            .next()
            .and_then(|(_, style)| {
                visible_styles
                    .all(|(_, other)| other == style)
                    .then_some(*style)
            })
            .unwrap_or_default();
        if style != TextStyle::default() {
            *doc.title_page.text_mut(field) = plain_text(text);
        }
        if !highland || style != TextStyle::default() {
            let mut format = doc.title_page.format(field);
            format.strikethrough = style.strikethrough;
            format.style = style;
            doc.title_page.set_format(field, format);
        }
    }
}

/// Strong Fountain markers used to distinguish Fountain syntax in `.txt` files
/// from ordinary prose before running the more permissive Fountain parser.
pub fn looks_like_fountain(source: &str) -> bool {
    if source.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
        return false;
    }
    let source = source.trim_start_matches('\u{feff}');
    let normalized = source::normalize(source);
    let lines = source::lines(&normalized);
    source.lines().any(|line| {
        let line = line.trim();
        title_field(line)
            .is_some_and(|(key, _)| TITLE_PAGE_KEYS.contains(&key.to_lowercase().as_str()))
            || looks_like_fountain_prefix(line)
            || line.starts_with("[[")
            || (line.starts_with('>') && line.ends_with('<'))
            || line.starts_with("/*")
            || line.ends_with(" ^")
            || is_highland_directive(line)
            || has_highland_include(line)
    }) || beat_macro_features(&lines).0
        || has_trailing_beat_settings(source)
        || obsidian_frontmatter(source).is_some()
        || has_obsidian_boneyard(source)
        || source.lines().any(|line| {
            line.contains("[[>")
                || line.contains("[[@")
                || line.to_ascii_lowercase().contains("[[todo:")
        })
}

fn looks_like_fountain_prefix(line: &str) -> bool {
    if let Some(rest) = line.strip_prefix('@') {
        return !rest.trim().is_empty() && rest.chars().count() <= 42;
    }
    if let Some(rest) = line.strip_prefix('!') {
        return !rest.trim().is_empty();
    }
    if let Some(rest) = line.strip_prefix('.') {
        return scene(rest.trim());
    }
    if line.starts_with('#') {
        return line
            .trim_start_matches('#')
            .starts_with(char::is_whitespace)
            && !line.trim_start_matches('#').trim().is_empty();
    }
    if let Some(rest) = line.strip_prefix('=') {
        return !rest.trim().is_empty() && !rest.starts_with('=');
    }
    false
}
fn set_title(d: &mut Document, key: &str, value: &str) {
    // Some editors place author, date, and description in Info lines.
    if key == "info" {
        let lower = value.to_lowercase();
        if lower.starts_with("written by ") {
            d.title_page.credit = "Written by".into();
            d.title_page.author = value[11..].trim().into();
        } else if value
            .as_bytes()
            .windows(4)
            .any(|s| s.iter().all(u8::is_ascii_digit))
        {
            d.title_page.draft_date = value.into();
        } else if !value.is_empty() {
            if !d.title_page.source.is_empty() {
                d.title_page.source.push('\n');
            }
            d.title_page.source.push_str(value);
        }
        return;
    }
    let field = match key {
        "title" => &mut d.title_page.title,
        "credit" => &mut d.title_page.credit,
        "author" | "authors" => &mut d.title_page.author,
        "source" => &mut d.title_page.source,
        "draft date" | "date" => &mut d.title_page.draft_date,
        "contact" => &mut d.title_page.contact,
        _ => return,
    };
    append_line(field, value);
}

fn append_line(text: &mut String, new_line: &str) {
    if !text.is_empty() {
        text.push('\n');
    }
    text.push_str(new_line);
}

pub(crate) fn import_limits(input: &str, highland: bool) -> Vec<String> {
    let mut limits = Vec::new();
    let normalized = source::normalize(input);
    let lines = source::lines(&normalized);
    if lines
        .iter()
        .flat_map(|line| &line.annotations)
        .any(|annotation| matches!(annotation, Annotation::Boneyard(_)))
    {
        limits.push(if highland {
            "Highland boneyard text stays hidden and is retained for Fountain export. Inline comments move to paragraph boundaries."
        } else {
            "Boneyard text is hidden in the editor and preserved on Fountain export. Inline comments move to paragraph boundaries."
        }.into());
    }
    if lines.iter().any(|line| {
        !line.hidden()
            && line
                .annotations
                .iter()
                .any(|annotation| matches!(annotation, Annotation::Note(_)))
    }) {
        limits.push("Inline Fountain notes are retained as paragraph notes. Their original character positions are unavailable.".into());
    }
    for limitation in detect_import(input).limitations {
        if !limits.contains(&limitation) {
            limits.push(limitation);
        }
    }
    limits
}

fn parenthetical_end(lines: &[Line<'_>], start: usize) -> Option<usize> {
    for (index, line) in lines.iter().enumerate().skip(start) {
        if line.hidden() {
            continue;
        }
        let text = line.text.trim();
        if source::blank(&line.text)
            || index > start && (text.starts_with('(') || explicit(text, false).is_some())
        {
            return None;
        }
        if text.ends_with(')') {
            return Some(index);
        }
    }
    None
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn weak_ellipsis_punctuation_does_not_identify_fountain_input() {
        assert!(!looks_like_fountain(
            "An action line... followed by another.\n\nINT. ROOM - NIGHT\n\n..."
        ));
        assert!(looks_like_fountain(".INT. ROOM - NIGHT"));
        assert!(looks_like_fountain("Title: Night Train"));
    }

    #[test]
    fn supplied_fountain_retains_info_title_fields_and_matches_fdx_body() {
        let d = read(include_str!(
            "../../../../../../assets/samples/turning-over-a-new-leaf.fountain"
        ))
        .unwrap();
        let fdx = crate::fdx::read(include_str!(
            "../../../../../../assets/samples/turning-over-a-new-leaf.fdx"
        ))
        .unwrap();
        for field in scrupulous_studio_doc::TitleField::ALL {
            assert_eq!(d.title_page.text(field), fdx.title_page.text(field));
        }
        // The supplied Fountain includes automatic continuation cues.
        let body_text = |p: &Paragraph| {
            let text = p.text.trim();
            let text = if p.kind == Element::Character {
                text.strip_suffix(" (CONT’D)")
                    .or_else(|| text.strip_suffix(" (CONT'D)"))
                    .unwrap_or(text)
            } else {
                text
            };
            (p.kind, text.to_owned())
        };
        assert_eq!(
            d.paragraphs.iter().map(body_text).collect::<Vec<_>>(),
            fdx.paragraphs.iter().map(body_text).collect::<Vec<_>>()
        );
    }
    #[test]
    fn multiline_note_on_cue_does_not_break_dialogue() {
        let d = read("@MIRA\n[[Line one\nLine two]]\nKeep listening.").unwrap();
        assert_eq!(d.notes[0].text, "Line one\nLine two");
        assert_eq!(d.paragraphs[1].kind, Element::Dialogue);
        let again = read(&write(&d)).unwrap();
        assert_eq!(again.paragraphs[1].kind, Element::Dialogue);
        assert_eq!(again.notes[0].text, d.notes[0].text);
    }
    #[test]
    fn title_dialogue_notes_and_boneyard() {
        let d=read("Title: Night Train\nAuthor: Writer\n\nINT. TRAIN - NIGHT #12A#\n\n@McKay\n(quietly)\nHello.\nStill here.\n\n/* hidden\ntext */\n\n[[A note]]\n\n>THE END<").unwrap();
        assert_eq!(d.title_page.title, "Night Train");
        assert_eq!(d.paragraphs[0].scene_number.as_deref(), Some("12A"));
        assert_eq!(d.paragraphs[3].text, "Hello.\nStill here.");
        assert_eq!(d.notes.len(), 1);
        assert!(!d.paragraphs.iter().any(|p| p.text.contains("hidden")));
    }
    #[test]
    fn forced_action_round_trips_and_dual_dialogue() {
        let d = read("!EXT. THIS IS ACTION\n\nA\nOne.\n\nB ^\nTwo.").unwrap();
        assert_eq!(d.paragraphs[0].kind, Element::Action);
        assert!(d.paragraphs[3].dual);
        let again = read(&write(&d)).unwrap();
        assert_eq!(
            d.paragraphs
                .iter()
                .map(|p| (p.kind, &p.text, p.dual))
                .collect::<Vec<_>>(),
            again
                .paragraphs
                .iter()
                .map(|p| (p.kind, &p.text, p.dual))
                .collect::<Vec<_>>()
        );
    }
    #[test]
    fn fountain_annotations_survive_native_save_and_keep_the_script_readable() {
        use std::path::Path;
        let source = concat!(
            "Title: **After Hours**\n",
            "Production Code: EG:14\n",
            "Contact:\n    Station 12\n    https://example.test\n",
            "Author: Nia\nAuthors:\n    Léon\n    周文\n\n",
            "/* Before the script. */\n",
            "## Third shift\n\n",
            "INT. DEPOT - NIGHT #A-2.1#[[Check scene number]]\n",
            "= The station closes.\n",
            "= The alarm stays on.\n\n",
            "MIRA (on the radio)\n",
            "[[The cue can have a note.]]\n",
            "Look[[Check this /* literal */\n  \nStill looking.]] out.[[Second note]]\n",
            "/*\n",
            "INT. ORIGINAL ENDING - DAY\n\n",
            "This scene is cut.\n",
            "*/\n\n",
            "JULES ^\n",
            "I see it.\n",
        );
        let d = crate::decode_with_adaptive_document_extension(
            Path::new("script.fountain"),
            source.as_bytes(),
            true,
        )
        .unwrap();
        assert_eq!(d.title_page.title, "After Hours");
        assert!(d.title_page.format(TitleField::Title).style.bold);
        assert_eq!(d.title_page.author, "Nia\nLéon\n周文");
        assert_eq!(d.title_page.contact, "Station 12\nhttps://example.test");
        assert_eq!(
            d.fountain.extra_title_fields,
            [("Production Code".into(), "EG:14".into())]
        );
        assert_eq!(d.paragraphs.len(), 6);
        assert_eq!(d.paragraphs[0].kind, Element::Section);
        assert!(d.show_scene_numbers);
        assert_eq!(d.paragraphs[1].scene_number.as_deref(), Some("A-2.1"));
        assert_eq!(
            d.paragraphs[1].synopsis,
            "The station closes.\nThe alarm stays on."
        );
        assert_eq!(d.paragraphs[3].text, "Look out.");
        assert_eq!(
            d.notes[2].text,
            "Check this /* literal */\n\nStill looking."
        );
        assert_eq!(d.notes[2].paragraph, d.paragraphs[3].id);
        assert_eq!(d.notes[3].text, "Second note");
        assert!(d.paragraphs[4].dual);
        assert_eq!(d.fountain.boneyard.len(), 2);

        let native = Path::new("script.scrupulous");
        let restored = crate::decode(native, &crate::encode(native, &d).unwrap()).unwrap();
        assert_eq!(restored.fountain, d.fountain);
        let output = crate::encode_format(crate::ExportFormat::Fountain, &restored).unwrap();
        let again = read(std::str::from_utf8(&output).unwrap()).unwrap();
        assert_eq!(
            again
                .fountain
                .boneyard
                .iter()
                .map(|b| &b.text)
                .collect::<Vec<_>>(),
            d.fountain
                .boneyard
                .iter()
                .map(|b| &b.text)
                .collect::<Vec<_>>()
        );
        assert_eq!(
            again
                .paragraphs
                .iter()
                .map(|p| (p.kind, &p.text, p.dual))
                .collect::<Vec<_>>(),
            d.paragraphs
                .iter()
                .map(|p| (p.kind, &p.text, p.dual))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            again.notes.iter().map(|n| &n.text).collect::<Vec<_>>(),
            d.notes.iter().map(|n| &n.text).collect::<Vec<_>>()
        );
        assert_eq!(write(&again).as_bytes(), output);
    }

    #[test]
    fn import_respects_whitespace_and_forced_elements() {
        let source = concat!(
            "\u{feff}INT./EXT. LIFT - NIGHT\r\n",
            "\tA bell sounds.   \r\n\r\n\r\n",
            "!  THERE IS NO ANSWER.  \r\n",
            "    ...silence.\r\n\r\n",
            "23\r\nNumerals alone stay in action.\r\n\r\n",
            "CUT TO: \r\n\r\n",
            "@伊藤\r\n\tUnderstood.\r\n  \r\n\tTurn the key.\r\n",
            "(quietly\r\n  this time)\r\n",
            "~A line of song.\r\n~Another line.\r\n",
            "End of speech.\r\n",
            "===\r\n",
            "> A TITLE <\r\n> A SUBTITLE <\r\n",
        );
        let d = read(source).unwrap();
        let paragraphs = d
            .paragraphs
            .iter()
            .map(|p| (p.kind, p.text.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(
            paragraphs,
            [
                (Element::SceneHeading, "INT./EXT. LIFT - NIGHT"),
                (Element::Action, "    A bell sounds.   "),
                (Element::Action, ""),
                (Element::Action, "  THERE IS NO ANSWER.  \n    ...silence."),
                (Element::Action, "23\nNumerals alone stay in action."),
                (Element::Action, "CUT TO: "),
                (Element::Character, "伊藤"),
                (Element::Dialogue, "Understood.\n\nTurn the key."),
                (Element::Parenthetical, "(quietly\nthis time)"),
                (Element::Lyrics, "A line of song.\nAnother line."),
                (Element::Dialogue, "End of speech."),
                (Element::PageBreak, ""),
                (Element::Centered, "A TITLE\nA SUBTITLE"),
            ]
        );
        assert_eq!(write(&read(&write(&d)).unwrap()), write(&d));
    }

    #[test]
    fn writer_preserves_literal_markers_in_context() {
        let mut d = read("INT. HALL - DAY\n\nAGENT\nStart.\n\nBELL ^\nStop.").unwrap();
        d.paragraphs[0].text.push_str(" #A#");
        d.paragraphs[0].scene_number = Some("32B".into());
        d.paragraphs[2].text = "!I mean it.\n(That's a line of speech.)\n\n~#@\nA literal [[mark]] beside /* marks */.".into();
        d.paragraphs[3].text.push('^');
        d.paragraphs
            .push(Paragraph::new(d.next_id, Element::Transition, "Move <"));
        d.next_id += 1;
        let note = Note {
            id: d.next_id,
            paragraph: d.paragraphs[2].id,
            resolved: false,
            text: "A literal ]] and [[ here.\n\nEnd with ]".into(),
        };
        d.next_id += 1;
        d.notes.push(note);
        let output = write(&d);
        let again = read(&output).unwrap();
        for (actual, expected) in again.paragraphs.iter().zip(&d.paragraphs) {
            assert_eq!(
                (actual.kind, &actual.text, &actual.scene_number, actual.dual),
                (
                    expected.kind,
                    &expected.text,
                    &expected.scene_number,
                    expected.dual
                ),
                "{output}"
            );
        }
        assert_eq!(again.paragraphs.len(), d.paragraphs.len());
        assert_eq!(again.notes[0].text, d.notes[0].text);
    }

    #[test]
    fn export_applies_styles_and_respects_export_options() {
        use crate::{DocumentExportOptions, ExportFormat, encode_format_with_options};
        use scrupulous_studio_doc::{TextStyleRange, emphasis::styled_chars};
        let mut d = read("Title: Night Shift\n\nINT. OFFICE - DAY #19a#\n= Outline only\n\n!Café noir \\*lit\\*\n\n===").unwrap();
        let action = &mut d.paragraphs[1];
        action.style_ranges.push(TextStyleRange {
            start: 0,
            end: 4,
            style: TextStyle {
                bold: true,
                ..TextStyle::default()
            },
        });
        action.style_ranges.push(TextStyleRange {
            start: 5,
            end: 9,
            style: TextStyle {
                italic: true,
                underline: true,
                ..TextStyle::default()
            },
        });
        let output = write_with_report(&d);
        assert!(output.losses.is_empty(), "{:?}", output.losses);
        let again = read(&output.text).unwrap();
        let visible = styled_chars(&again.paragraphs[1].text);
        assert_eq!(
            visible.iter().map(|c| c.character).collect::<String>(),
            "Café noir *lit*"
        );
        assert!(visible[0..4].iter().all(|c| c.style.bold));
        assert!(
            visible[5..9]
                .iter()
                .all(|c| c.style.italic && c.style.underline)
        );

        let options = DocumentExportOptions {
            include_title_page: Some(false),
            include_scene_numbers: Some(false),
            include_outline_elements: Some(false),
            preserve_page_breaks: Some(false),
            preserve_inline_formatting: Some(false),
            ..DocumentExportOptions::default()
        };
        let output = encode_format_with_options(ExportFormat::Fountain, &d, &options).unwrap();
        let again = read(std::str::from_utf8(&output).unwrap()).unwrap();
        assert!(!again.include_title_page);
        assert_eq!(again.paragraphs.len(), 2);
        assert!(again.paragraphs[0].scene_number.is_none());
        assert!(again.paragraphs[0].synopsis.is_empty());
        let visible = styled_chars(&again.paragraphs[1].text);
        assert!(visible.iter().all(|c| c.style == TextStyle::default()));
        assert_eq!(
            visible.iter().map(|c| c.character).collect::<String>(),
            "Café noir *lit*"
        );
    }

    #[test]
    fn malformed_markup_falls_back_to_visible_text() {
        let d = read("Normal action [[unclosed\n\nThat stays visible.\n\n/* unclosed\n\n.SCOPE POV #bad/number#\n\n@Mira \\^\nUnderstood.\n\n...where now?").unwrap();
        assert_eq!(d.notes.len(), 0);
        assert!(d.fountain.boneyard.is_empty());
        assert_eq!(d.paragraphs[0].text, "Normal action [[unclosed");
        assert_eq!(d.paragraphs[2].text, "/* unclosed");
        assert_eq!(d.paragraphs[3].text, "SCOPE POV #bad/number#");
        assert!(d.paragraphs[3].scene_number.is_none());
        assert!(!d.paragraphs[4].dual);
        assert_eq!(d.paragraphs[4].text, "Mira ^");
        assert_eq!(d.paragraphs[6].kind, Element::Action);
        assert!(
            !read("CUT TO:\n\nEXT. ROOF - DAY")
                .unwrap()
                .include_title_page
        );
    }
}
