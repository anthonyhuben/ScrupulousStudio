use serde_json::Value;
use std::{error::Error, process::Command};

#[test]
fn probe_runs_all_routes_and_keeps_the_report_when_an_adapter_fails() -> Result<(), Box<dyn Error>>
{
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("screenplay.md");
    std::fs::write(
        &path,
        "Title: Relay\n\n.INT. LAB - NIGHT #12#\n\nA relay clicks.\n\nCUT TO:\n\nEXT. LAB - NIGHT\n\nThe windows go dark.\n",
    )?;
    let missing = directory.path().join("missing.fdx");
    let output = Command::new(env!("CARGO_BIN_EXE_scrupulous-studio-cli"))
        .args([
            "import-debug",
            "probe",
            "--mode",
            "all",
            "--as",
            "FinalDraft",
            "--details",
            "--fail-on-error",
        ])
        .args([&path, &missing])
        .output()?;

    assert!(!output.status.success());
    let report: Value = serde_json::from_slice(&output.stdout)?;
    let file = &report["files"][0];
    assert_eq!(report["mode"], "all");
    assert_eq!(file["automatic"]["selected_adapter"], "Markdown");
    let content = &file["alternate_modes"][0];
    assert_eq!(content["mode"], "content");
    assert_eq!(content["selected_adapter"], "Fountain");
    assert_eq!(content["document"]["details"]["numbered_scene_headings"], 1);
    assert_eq!(content["finalization"]["removed_redundant_cuts"], 1);
    let adaptive = &file["alternate_modes"][1];
    assert_eq!(adaptive["mode"], "adaptive");
    assert_eq!(adaptive["adaptive_stages"][0], "checking_signatures");
    assert_eq!(adaptive["adaptive_text_signals"]["fountain"], true);
    assert_eq!(file["explicit"][0]["failure_stage"], "decode");
    assert_eq!(file["explicit"][0]["attempts"][0]["adapter"], "FinalDraft");
    assert!(file["explicit"][0]["attempts"][0]["error"].is_string());
    let details = file["adapter_details"]
        .as_array()
        .ok_or("Missing adapter details")?;
    assert!(details.iter().any(|detail| {
        detail["adapter"] == "Fountain"
            && detail["source_inspection"]["report"]["features"]
                .as_array()
                .is_some_and(|features| features.contains(&Value::from("SceneNumbers")))
    }));
    assert!(report["files"][1]["read_error"].is_string());
    Ok(())
}

#[test]
fn compare_aligns_an_insertion_and_detects_inline_markup() -> Result<(), Box<dyn Error>> {
    let directory = tempfile::tempdir()?;
    let before = directory.path().join("before.fountain");
    let after = directory.path().join("after.dat");
    std::fs::write(
        &before,
        "Title: Relay\n\nINT. LAB - NIGHT\n\nThe door *opens*.\n\nThe lights dim.\n",
    )?;
    std::fs::write(
        &after,
        "Title: Relay\n\nINT. LAB - NIGHT\n\nA shadow crosses the room.\n\nThe door **opens**.\n\nThe lights dim.\n",
    )?;
    let output = Command::new(env!("CARGO_BIN_EXE_scrupulous-studio-cli"))
        .args([
            "import-debug",
            "compare",
            "--after-as",
            "Fountain",
            "--fail-on-diff",
        ])
        .args([&before, &after])
        .output()?;

    assert!(!output.status.success());
    let report: Value = serde_json::from_slice(&output.stdout)?;
    let comparison = &report["comparison"];
    assert_eq!(comparison["added"], 1);
    assert_eq!(comparison["modified"], 1);
    assert_eq!(comparison["removed"], 0);
    let changes = &comparison["paragraph_changes"];
    assert_eq!(changes[0]["after"]["index"], 2);
    assert!(changes[0]["after"].get("text_preview").is_none());
    assert_eq!(changes[1]["before"]["index"], 2);
    assert_eq!(changes[1]["after"]["index"], 3);
    assert!(changes[1]["fields"].as_array().is_some_and(|fields| {
        fields.contains(&Value::from("inline_markup")) || fields.contains(&Value::from("style"))
    }));

    let identical = Command::new(env!("CARGO_BIN_EXE_scrupulous-studio-cli"))
        .args(["import-debug", "compare", "--fail-on-diff"])
        .args([&before, &before])
        .output()?;
    assert!(identical.status.success());
    let identical: Value = serde_json::from_slice(&identical.stdout)?;
    assert_eq!(identical["comparison"]["changed"], false);
    Ok(())
}

#[test]
fn pdf_audit_reports_page_counts_and_failures_without_source_names() -> Result<(), Box<dyn Error>> {
    let directory = tempfile::tempdir()?;
    let script = directory.path().join("private-filename.pdf");
    let malformed = directory.path().join("private-malformed.pdf");
    let content = "BT /F1 12 Tf 1 0 0 1 108 711 Tm (INT. LAB - NIGHT) Tj \
        1 0 0 1 108 685 Tm (A private line remains in the source.) Tj ET\n";
    let pdf = format!(
        "%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n\
        2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n\
        3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] \
        /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >> endobj\n\
        4 0 obj << /Length {} >> stream\n{content}endstream\nendobj\n\
        5 0 obj << /Type /Font /Subtype /Type1 /BaseFont /Courier >> endobj\n%%EOF\n",
        content.len()
    );
    std::fs::write(&script, pdf)?;
    std::fs::write(&malformed, b"%PDF-1.4\n%%EOF\n")?;
    let output = Command::new(env!("CARGO_BIN_EXE_scrupulous-studio-cli"))
        .args([
            "import-debug",
            "pdf-audit",
            "--anonymous",
            "--fail-on-error",
        ])
        .args([&script, &malformed])
        .output()?;
    assert!(!output.status.success());
    let json = std::str::from_utf8(&output.stdout)?;
    assert!(!json.contains("private-"));
    assert!(!json.contains("A private line"));
    let report: Value = serde_json::from_str(json)?;
    assert_eq!(report["files_imported"], 1);
    assert_eq!(report["files_failed"], 1);
    let file = &report["files"][0];
    assert_eq!(file["input_index"], 1);
    assert_eq!(file["source_page_count"], 1);
    assert_eq!(file["screenplay_body_start_page"], 1);
    assert_eq!(file["pages"][0]["native_text"]["lines"], 2);
    assert_eq!(file["pages"][0]["output_elements"]["Scene Heading"], 1);
    assert!(report["files"][1]["import_error"].is_string());

    let probe = Command::new(env!("CARGO_BIN_EXE_scrupulous-studio-cli"))
        .args(["import-debug", "probe"])
        .arg(&malformed)
        .output()?;
    let report: Value = serde_json::from_slice(&probe.stdout)?;
    let attempts = report["files"][0]["automatic"]["attempts"]
        .as_array()
        .ok_or("No PDF import attempts in probe output")?;
    assert_eq!(attempts.len(), 1);
    assert_eq!(attempts[0]["adapter"], "Pdf");
    Ok(())
}
