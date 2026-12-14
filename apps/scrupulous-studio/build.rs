use std::{
    env,
    error::Error,
    io,
    path::{Path, PathBuf},
    process::Command,
};

fn main() -> Result<(), Box<dyn Error>> {
    let repo_root = Path::new(&env::var("CARGO_MANIFEST_DIR")?).join("../..");
    let engine_script = repo_root.join("scripts/build-transcription-engine.sh");
    let engine_script_windows = repo_root.join("scripts/build-transcription-engine.ps1");
    let target = env::var("TARGET")?;
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").ok_or("Cargo did not set OUT_DIR")?);
    let profile_dir = out_dir
        .ancestors()
        .nth(3)
        .ok_or("Could not determine the Cargo output directory")?;
    let executable_name = if target.contains("windows") {
        "transcribe-cli.exe"
    } else {
        "transcribe-cli"
    };
    let engine_path = profile_dir.join(executable_name);
    let upstream_license = profile_dir.join("transcribe.cpp-LICENSE");
    let third_party_licenses = profile_dir.join("transcribe.cpp-THIRD-PARTY-LICENSES.md");

    println!("cargo:rerun-if-changed={}", engine_script.display());
    println!("cargo:rerun-if-changed={}", engine_script_windows.display());
    println!("cargo:rerun-if-changed={}", engine_path.display());
    println!("cargo:rerun-if-changed={}", upstream_license.display());
    println!("cargo:rerun-if-changed={}", third_party_licenses.display());
    println!("cargo:rerun-if-env-changed=CMAKE");

    if engine_path.is_file() && upstream_license.is_file() && third_party_licenses.is_file() {
        println!(
            "cargo:warning=Using the local transcription engine at {}",
            engine_path.display()
        );
        return Ok(());
    }

    println!("cargo:warning=Building the local transcription engine for {target}");
    let status = if target.contains("windows") {
        Command::new("powershell")
            .args([
                "-NoLogo",
                "-NoProfile",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(&engine_script_windows)
            .arg(profile_dir)
            .status()?
    } else {
        Command::new("bash")
            .arg(&engine_script)
            .arg(profile_dir)
            .arg(&target)
            .status()?
    };

    if !status.success() {
        return Err(io::Error::other(format!(
            "transcription engine build failed with status {status}"
        ))
        .into());
    }
    Ok(())
}
