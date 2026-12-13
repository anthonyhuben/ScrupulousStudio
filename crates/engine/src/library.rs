//! Bounded, compact workspace persistence using the same atomic writer as scripts.
use crate::{Error, Result, io::atomic_write};
use scrupulous_studio_doc::{Library, MAX_FILE_BYTES};
use serde::{Deserialize, Serialize};
use std::{io::Read, path::Path};

const WORKSPACE_FORMAT: &str = "ScriptCraft Workspace";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WorkspaceEnvelope {
    format: String,
    version: u32,
    workspace: Library,
}

pub fn encode(library: &Library) -> Result<Vec<u8>> {
    library.validate()?;
    let bytes = scrupulous_switcher::encode_native_json(&WorkspaceEnvelope {
        format: WORKSPACE_FORMAT.into(),
        version: 1,
        workspace: library.clone(),
    })?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(Error::Invalid("Workspace file exceeds 16 MiB".into()));
    }
    Ok(bytes)
}

pub fn decode(bytes: &[u8]) -> Result<Library> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(Error::Invalid("Workspace file exceeds 16 MiB".into()));
    }
    let envelope: WorkspaceEnvelope = scrupulous_switcher::decode_native_json(bytes)?;
    if envelope.format != WORKSPACE_FORMAT || envelope.version != 1 {
        return Err(Error::Invalid("Unsupported Scrupulous workspace".into()));
    }
    let mut workspace = envelope.workspace;
    for project in &mut workspace.projects {
        for entry in &mut project.documents {
            std::sync::Arc::make_mut(&mut entry.document).migrate_production(false);
        }
    }
    workspace.validate()?;
    Ok(workspace)
}

pub fn is_workspace_bytes(bytes: &[u8]) -> bool {
    let Ok(envelope) = scrupulous_switcher::decode_native_json::<serde_json::Value>(bytes) else {
        return false;
    };
    envelope
        .get("format")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|format| format == WORKSPACE_FORMAT)
        && envelope.get("version").and_then(serde_json::Value::as_u64) == Some(1)
        && envelope.get("workspace").is_some()
}

pub fn is_workspace(path: &Path) -> bool {
    let Some(extension) = path.extension().and_then(|extension| extension.to_str()) else {
        return false;
    };
    if !matches!(
        extension,
        "scrupulous-project" | "scrupulous-project-recovery"
    ) {
        return false;
    }
    read_bytes(path)
        .ok()
        .is_some_and(|bytes| is_workspace_bytes(&bytes))
}

pub fn save(path: &Path, library: &Library) -> Result<()> {
    if !matches!(
        path.extension().and_then(|extension| extension.to_str()),
        Some("scrupulous-project" | "scrupulous-project-recovery")
    ) {
        return Err(Error::Invalid(
            "Save workspaces as .scrupulous-project".into(),
        ));
    }
    atomic_write(path, &encode(library)?)
}

pub fn open(path: &Path) -> Result<Library> {
    if !matches!(
        path.extension().and_then(|extension| extension.to_str()),
        Some("scrupulous-project" | "scrupulous-project-recovery")
    ) {
        return Err(Error::Invalid(
            "Open workspaces from .scrupulous-project files".into(),
        ));
    }
    decode(&read_bytes(path)?)
}

fn read_bytes(path: &Path) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(Error::Invalid("Workspace file exceeds 16 MiB".into()));
    }
    Ok(bytes)
}
