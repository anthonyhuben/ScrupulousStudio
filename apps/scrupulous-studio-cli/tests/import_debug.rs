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
