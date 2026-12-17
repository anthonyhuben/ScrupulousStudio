use super::{DocumentSummary, describe_document, print_json, read_input};
use scrupulous_switcher::{MAX_PDF_IMPORT_BYTES, pdf_import::PdfImportAudit};
use serde::Serialize;
use std::{collections::BTreeMap, error::Error, path::Path};

const USAGE: &str = "Usage: scrupulous-studio-cli import-debug pdf-audit [--anonymous] [--issues-only] [--fail-on-error] INPUT...";

#[derive(Serialize)]
struct FileAudit<'a> {
    input_index: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<&'a str>,
    source_bytes: Option<usize>,
    document: Option<DocumentSummary>,
    read_error: Option<String>,
    import_error: Option<String>,
    findings: BTreeMap<&'static str, usize>,
    #[serde(flatten)]
    audit: PdfImportAudit,
}

fn audit_pdf(input_index: usize, input: &str, anonymous: bool, issues_only: bool) -> FileAudit<'_> {
    let mut report = FileAudit {
        input_index,
        path: (!anonymous).then_some(input),
        source_bytes: None,
        document: None,
        read_error: None,
        import_error: None,
        findings: BTreeMap::new(),
        audit: PdfImportAudit::default(),
    };
    let bytes = match read_input(Path::new(input), MAX_PDF_IMPORT_BYTES) {
        Ok(bytes) => bytes,
        Err(error) => {
            report.read_error = Some(error.to_string());
            return report;
        }
    };
    report.source_bytes = Some(bytes.len());
    let (audit, result) = PdfImportAudit::read(&bytes);
    report.audit = audit;
    match result {
        Ok(document) => report.document = Some(describe_document(&document, true)),
        Err(error) => report.import_error = Some(error.to_string()),
    }
    report.findings = report.audit.summarize();
    if issues_only {
        report.audit.pages.retain(|page| !page.findings.is_empty());
    }
    report
}

pub(super) fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    if matches!(args, [help] if help == "--help" || help == "-h") {
        println!("{USAGE}");
        return Ok(());
    }
    let mut anonymous = false;
    let mut issues_only = false;
    let mut fail_on_error = false;
    let mut paths = Vec::new();
    let mut args = args.iter().map(String::as_str);
    while let Some(option) = args.next() {
        match option {
            "--anonymous" => anonymous = true,
            "--issues-only" => issues_only = true,
            "--fail-on-error" => fail_on_error = true,
            "--" => {
                paths.extend(args);
                break;
            }
            flag if flag.starts_with('-') && flag != "-" => {
                return Err(format!("Unknown PDF audit option '{flag}'\n{USAGE}").into());
            }
            input => paths.push(input),
        }
    }
    if paths.is_empty() || paths.iter().filter(|path| **path == "-").count() > 1 {
        return Err(
            format!("Provide at least one input, using stdin at most once.\n{USAGE}").into(),
        );
    }

    #[derive(Serialize)]
    struct Report<'a> {
        kind: &'static str,
        files_imported: usize,
        files_failed: usize,
        source_pages: usize,
        findings: BTreeMap<&'static str, usize>,
        files: Vec<FileAudit<'a>>,
    }
    let mut report = Report {
        kind: "pdf_import_audit",
        files_imported: 0,
        files_failed: 0,
        source_pages: 0,
        findings: BTreeMap::new(),
        files: Vec::with_capacity(paths.len()),
    };
    for (index, path) in paths.into_iter().enumerate() {
        let file = audit_pdf(index + 1, path, anonymous, issues_only);
        report.files_imported += usize::from(file.document.is_some());
        report.files_failed += usize::from(file.document.is_none());
        report.source_pages += file.audit.source_page_count.unwrap_or_default();
        for (&finding, &pages) in &file.findings {
            *report.findings.entry(finding).or_default() += pages;
        }
        report.files.push(file);
    }
    print_json(&report)?;
    if fail_on_error && report.files_failed > 0 {
        return Err(format!(
            "PDF import or read failed for {} input(s)",
            report.files_failed
        )
        .into());
    }
    Ok(())
}
