use crate::{bounded_read, bounded_read_from, format_token, print_json, write_fdx_export};
use scrupulous_switcher::{
    ImportFormat, MAX_PDF_IMPORT_BYTES, extension,
    fdx::diagnostics::{FdxInspection, inspect_import},
    highland::diagnostics as highland,
    import_probe::{
        ImportAdapter, ImportAttempt, ImportBasis, ImportProbeMode, OtherImportAdapter, probe,
    },
    is_supported_input_extension, max_input_bytes,
};
use serde::Serialize;
use std::{collections::BTreeMap, error::Error, io, path::Path};

const HELP: &str = "Usage:
  scrupulous-studio-cli import-debug formats
  scrupulous-studio-cli import-debug probe [--mode path|content|adaptive] [--as ADAPTER]... INPUT...
  scrupulous-studio-cli import-debug fdx INPUT...
  scrupulous-studio-cli import-debug fdx-compare BEFORE AFTER
  scrupulous-studio-cli import-debug fdx-roundtrip INPUT [--native-intermediate] [--recalculate-fdx-scenes]
  scrupulous-studio-cli import-debug highland INPUT...
  scrupulous-studio-cli import-debug highland-compare BEFORE AFTER

Reports JSON. Path mode opens by filename, content mode ignores the filename, and adaptive
mode uses Studio's adaptive import. Use - for stdin. Repeat --as to test individual adapters
without cross-format fallback. Use formats to list adapter names. Use fdx to inspect native
FDX XML and import issues, fdx-compare to compare documents, and fdx-roundtrip to test both
revision conversions in memory. The return export uses native FDX.
Use highland to inspect the selected TextBundle source, and highland-compare to compare
source text, archive parts, and editable paragraphs.";

#[derive(Serialize)]
struct FormatEntry {
    adapter: ImportAdapter,
    label: &'static str,
    extensions: &'static [&'static str],
}

fn formats() -> Vec<FormatEntry> {
    let mut formats: Vec<_> = ImportFormat::ALL
        .iter()
        .copied()
        .filter(|format| *format != ImportFormat::Debugging)
        .map(|format| FormatEntry {
            adapter: format.into(),
            label: format.label(),
            extensions: format.filter_extensions(),
        })
        .collect();
    use OtherImportAdapter::*;
    for (adapter, label, extensions) in [
        (
            Native,
            "Scrupulous single document",
            &[
                "scrupulous",
                "scrupulous-deck",
                "scrupulous-board",
                "scrupulous-subs",
            ][..],
        ),
        (AvidScript, "Avid Script-Based Editing", &["txt"][..]),
        (Scheduling, "Open Scheduling Format", &["xml"][..]),
        (
            ImageScan,
            "Adaptive image scan",
            &["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff"][..],
        ),
    ] {
        formats.push(FormatEntry {
            adapter: adapter.into(),
            label,
            extensions,
        });
    }
    formats
}

fn parse_adapter(value: &str, formats: &[FormatEntry]) -> Result<ImportAdapter, Box<dyn Error>> {
    let token = format_token(value);
    let normalized = token.replace('-', "");
    for format in formats {
        let name = match format.adapter {
            ImportAdapter::Format(format) => format!("{format:?}"),
            ImportAdapter::Other(adapter) => format!("{adapter:?}"),
        };
        if name.eq_ignore_ascii_case(&normalized) {
            return Ok(format.adapter);
        }
    }
    let mut matches = formats
        .iter()
        .filter(|entry| entry.extensions.contains(&token.as_str()));
    match (matches.next(), matches.next()) {
        (Some(entry), None) => Ok(entry.adapter),
        (Some(_), Some(_)) => Err(format!(
            "'{value}' matches multiple adapters. Use a name from import-debug formats."
        )
        .into()),
        _ => Err(format!("Unknown adapter '{value}'. See import-debug formats.").into()),
    }
}

#[derive(Serialize)]
struct ImportOutcome {
    imported: bool,
    selected_adapter: Option<ImportAdapter>,
    content_matches: Vec<ImportAdapter>,
    attempts: Vec<ImportAttempt>,
    document: Option<DocumentSummary>,
    error: Option<String>,
}

#[derive(Serialize)]
struct DocumentSummary {
    kind: scrupulous_studio_doc::DocumentKind,
    paragraphs: usize,
    words: usize,
    scenes: usize,
    subtitle_cues: usize,
    element_counts: BTreeMap<&'static str, usize>,
}

fn outcome(path: &Path, bytes: &[u8], mode: ImportProbeMode) -> ImportOutcome {
    let probe = probe(path, bytes, mode);
    let mut content_matches = Vec::new();
    for attempt in &probe.attempts {
        if attempt.basis == ImportBasis::Content && !content_matches.contains(&attempt.adapter) {
            content_matches.push(attempt.adapter);
        }
    }
    let (document, error) = match probe.result {
        Ok(document) => {
            let mut element_counts = BTreeMap::new();
            for paragraph in &document.paragraphs {
                *element_counts.entry(paragraph.kind.label()).or_default() += 1;
            }
            (
                Some(DocumentSummary {
                    kind: document.kind,
                    paragraphs: document.paragraphs.len(),
                    words: document.word_count(),
                    scenes: document.scenes().len(),
                    subtitle_cues: document
                        .paragraphs
                        .iter()
                        .filter(|paragraph| paragraph.subtitle_timing.is_some())
                        .count(),
                    element_counts,
                }),
                None,
            )
        }
        Err(error) => (None, Some(error.to_string())),
    };
    let selected_adapter = if document.is_some() {
        probe
            .attempts
            .iter()
            .rfind(|attempt| attempt.error.is_none())
            .map(|attempt| attempt.adapter)
    } else {
        None
    };
    ImportOutcome {
        imported: document.is_some(),
        selected_adapter,
        content_matches,
        attempts: probe.attempts,
        document,
        error,
    }
}

#[derive(Serialize)]
struct ExplicitOutcome {
    requested_adapter: ImportAdapter,
    #[serde(flatten)]
    outcome: ImportOutcome,
}

#[derive(Serialize)]
struct FileReport<'a> {
    path: &'a str,
    extension: String,
    supported_extension: bool,
    source_bytes: Option<u64>,
    input_limit_bytes: usize,
    read_error: Option<String>,
    zip: Option<ZipSummary>,
    automatic: Option<ImportOutcome>,
    explicit: Vec<ExplicitOutcome>,
}

#[derive(Serialize)]
struct ZipSummary {
    entry_count: Option<usize>,
    first_entries: Vec<String>,
    error: Option<String>,
}

fn zip_summary(bytes: &[u8]) -> Option<ZipSummary> {
    if !bytes.starts_with(b"PK\x03\x04") && !bytes.starts_with(b"PK\x05\x06") {
        return None;
    }
    Some(match scrupulous_switcher::zip::list_entry_paths(bytes) {
        Ok(entries) => ZipSummary {
            entry_count: Some(entries.len()),
            first_entries: entries.into_iter().take(20).collect(),
            error: None,
        },
        Err(error) => ZipSummary {
            entry_count: None,
            first_entries: Vec::new(),
            error: Some(error.to_string()),
        },
    })
}

fn read_input(path: &Path, limit: usize) -> Result<Vec<u8>, Box<dyn Error>> {
    if path == Path::new("-") {
        bounded_read_from(io::stdin().lock(), limit)
    } else {
        bounded_read(path, limit)
    }
}

fn file_report<'a>(
    input: &'a str,
    mode: ImportProbeMode,
    adapters: &[ImportAdapter],
) -> FileReport<'a> {
    let path = Path::new(input);
    let extension = extension(path);
    let limit = if mode == ImportProbeMode::Path && adapters.is_empty() {
        max_input_bytes(path)
    } else {
        MAX_PDF_IMPORT_BYTES
    };
    let mut report = FileReport {
        path: input,
        supported_extension: is_supported_input_extension(&extension),
        extension,
        source_bytes: None,
        input_limit_bytes: limit,
        read_error: None,
        zip: None,
        automatic: None,
        explicit: Vec::new(),
    };
    match read_input(path, limit) {
        Ok(bytes) => {
            report.source_bytes = Some(bytes.len() as u64);
            report.zip = zip_summary(&bytes);
            report.automatic = Some(outcome(path, &bytes, mode));
            report.explicit = adapters
                .iter()
                .map(|&adapter| ExplicitOutcome {
                    requested_adapter: adapter,
                    outcome: outcome(path, &bytes, ImportProbeMode::Explicit(adapter)),
                })
                .collect();
        }
        Err(error) => {
            report.source_bytes = (input != "-")
                .then(|| std::fs::metadata(path).ok())
                .flatten()
                .map(|metadata| metadata.len());
            report.read_error = Some(error.to_string());
        }
    }
    report
}

fn run_probe(args: &[String]) -> Result<(), Box<dyn Error>> {
    if matches!(args, [help] if help == "--help" || help == "-h") {
        println!("{HELP}");
        return Ok(());
    }
    let formats = formats();
    let mut mode = ImportProbeMode::Path;
    let mut adapters = Vec::new();
    let mut paths = Vec::new();
    let mut args = args.iter().map(String::as_str);
    while let Some(arg) = args.next() {
        match arg {
            "--mode" => {
                mode = match args.next() {
                    Some("path") => ImportProbeMode::Path,
                    Some("content") => ImportProbeMode::Content,
                    Some("adaptive") => ImportProbeMode::Adaptive,
                    _ => return Err("--mode requires path, content, or adaptive".into()),
                };
            }
            "--as" => {
                let adapter = parse_adapter(
                    args.next().ok_or("--as requires an adapter name")?,
                    &formats,
                )?;
                if !adapters.contains(&adapter) {
                    adapters.push(adapter);
                }
            }
            "--" => {
                paths.extend(args);
                break;
            }
            "-" => paths.push(arg),
            flag if flag.starts_with('-') => {
                return Err(format!("Unknown import-debug option '{flag}'").into());
            }
            path => paths.push(path),
        }
    }
    if paths.is_empty() {
        return Err(format!("import-debug probe requires at least one input file.\n{HELP}").into());
    }
    if paths.iter().filter(|path| **path == "-").count() > 1 {
        return Err("Use stdin only once per probe".into());
    }
    #[derive(Serialize)]
    struct Report<'a> {
        mode: ImportProbeMode,
        files: Vec<FileReport<'a>>,
    }
    let files = paths
        .into_iter()
        .map(|path| file_report(path, mode, &adapters))
        .collect();
    print_json(&Report { mode, files })
}

fn inspect_files<T: Serialize>(
    paths: &[String],
    inspect: impl Fn(&[u8]) -> scrupulous_switcher::Result<T>,
) -> Result<(), Box<dyn Error>> {
    if paths.iter().filter(|path| path.as_str() == "-").count() > 1 {
        return Err("Use stdin only once per inspection".into());
    }
    #[derive(Serialize)]
    struct Report<'a, T: Serialize> {
        path: &'a str,
        #[serde(flatten)]
        inspection: Option<T>,
        error: Option<String>,
    }
    let reports: Vec<_> = paths
        .iter()
        .map(|path| {
            let result = read_input(Path::new(path), scrupulous_studio_doc::MAX_FILE_BYTES)
                .and_then(|bytes| Ok(inspect(&bytes)?));
            match result {
                Ok(inspection) => Report {
                    path,
                    inspection: Some(inspection),
                    error: None,
                },
                Err(error) => Report {
                    path,
                    inspection: None,
                    error: Some(error.to_string()),
                },
            }
        })
        .collect();
    print_json(&reports)
}

fn compare_fdx(before: &str, after: &str) -> Result<(), Box<dyn Error>> {
    if before == "-" && after == "-" {
        return Err("Use stdin only once per comparison".into());
    }
    let read = |path: &str| -> Result<FdxInspection, Box<dyn Error>> {
        let bytes = read_input(Path::new(path), scrupulous_studio_doc::MAX_FILE_BYTES)?;
        Ok(FdxInspection::read(&bytes).map_err(|error| format!("{path}: {error}"))?)
    };
    let left = read(before)?;
    let right = read(after)?;
    let comparison = left.compare(&right)?;
    print_json(&serde_json::json!({
        "before": { "path": before, "structure": left.summary },
        "after": { "path": after, "structure": right.summary },
        "comparison": comparison,
    }))
}

fn compare_highland(before: &str, after: &str) -> Result<(), Box<dyn Error>> {
    if before == "-" && after == "-" {
        return Err("Use stdin only once per comparison".into());
    }
    let left = read_input(Path::new(before), scrupulous_studio_doc::MAX_FILE_BYTES)?;
    let right = read_input(Path::new(after), scrupulous_studio_doc::MAX_FILE_BYTES)?;
    print_json(&highland::compare(&left, &right)?)
}

fn roundtrip_fdx(args: &[String]) -> Result<(), Box<dyn Error>> {
    use scrupulous_switcher::ExportFormat::*;
    let Some((input, options)) = args.split_first() else {
        return Err("fdx-roundtrip requires an input file".into());
    };
    let mut native_intermediate = false;
    let mut recalculate = false;
    for option in options {
        match option.as_str() {
            "--native-intermediate" => native_intermediate = true,
            "--recalculate-fdx-scenes" => recalculate = true,
            _ => return Err(format!("Unknown fdx-roundtrip option '{option}'").into()),
        }
    }
    let path = Path::new(input);
    let bytes = read_input(path, scrupulous_studio_doc::MAX_FILE_BYTES)?;
    let before = FdxInspection::read(&bytes)?;
    let (intermediate, original) = match (before.summary.revision.as_deref(), native_intermediate) {
        (Some("5"), false) => (FinalDraft13, FinalDraft12Native),
        (Some("5"), true) => (FinalDraft13Native, FinalDraft12Native),
        (Some("6"), false) => (FinalDraft12, FinalDraft13Native),
        (Some("6"), true) => (FinalDraft12Native, FinalDraft13Native),
        _ => return Err("fdx-roundtrip requires an FDX revision 5 or 6 input".into()),
    };
    let mode = ImportProbeMode::Explicit(ImportFormat::FinalDraft.into());
    let document = probe(path, &bytes, mode).result?;
    let exported = write_fdx_export(&document, intermediate, false)?;
    let next_bytes = exported.xml.as_bytes();
    let middle = FdxInspection::read(next_bytes)?;
    let reopened = probe(path, next_bytes, mode).result?;
    let returned = write_fdx_export(&reopened, original, recalculate)?;
    let after = FdxInspection::read(returned.xml.as_bytes())?;
    print_json(&serde_json::json!({
        "path": input,
        "native_intermediate": native_intermediate,
        "recalculate_on_return": recalculate,
        "source": before.summary,
        "intermediate": middle.summary,
        "restored": after.summary,
        "intermediate_changes": before.compare(&middle)?,
        "roundtrip_changes": before.compare(&after)?,
        "intermediate_export_issues": exported.issues,
        "return_export_issues": returned.issues,
    }))
}

pub(super) fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    match args {
        [] => println!("{HELP}"),
        [help] if matches!(help.as_str(), "help" | "--help" | "-h") => println!("{HELP}"),
        [command] if command == "formats" => print_json(&formats())?,
        [command, rest @ ..] if command == "probe" => run_probe(rest)?,
        [command, paths @ ..] if command == "fdx" && !paths.is_empty() => {
            inspect_files(paths, inspect_import)?
        }
        [command, before, after] if command == "fdx-compare" => compare_fdx(before, after)?,
        [command, rest @ ..] if command == "fdx-roundtrip" => roundtrip_fdx(rest)?,
        [command, paths @ ..] if command == "highland" && !paths.is_empty() => {
            inspect_files(paths, highland::inspect)?
        }
        [command, before, after] if command == "highland-compare" => {
            compare_highland(before, after)?
        }
        _ => return Err(format!("Invalid import-debug command.\n{HELP}").into()),
    }
    Ok(())
}
