use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::RwLock,
};

use scrupulous_studio_doc::{Document, DocumentKind, MAX_FILE_BYTES};
use serde::Deserialize;
use serde_json::{Value, json};

use super::digest;
use crate::bounded_read;

const MAX_SCREENPLAYS: usize = 32;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    screenplays: Vec<Source>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    id: String,
    path: PathBuf,
    source_url: Option<String>,
}

pub(super) struct Library {
    pub entries: Vec<Entry>,
    pub revision_dir: Option<PathBuf>,
    copies: RwLock<BTreeMap<String, Entry>>,
}

#[derive(Clone)]
pub(super) struct Entry {
    pub id: String,
    path: PathBuf,
    pub source_url: Option<String>,
}

impl Library {
    pub fn empty(revision_dir: Option<&Path>) -> Result<Self, Box<dyn std::error::Error>> {
        let revision_dir = revision_dir.map(Path::canonicalize).transpose()?;
        if revision_dir.as_ref().is_some_and(|path| !path.is_dir()) {
            return Err("MCP revision output requires an existing directory".into());
        }
        Ok(Self {
            entries: Vec::new(),
            revision_dir,
            copies: RwLock::default(),
        })
    }

    pub fn open(
        path: &Path,
        manifest: bool,
        revision_dir: Option<&Path>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let sources = if manifest {
            let path = path.canonicalize()?;
            let parent = path.parent().ok_or("MCP library has no parent directory")?;
            let manifest: Manifest = serde_json::from_slice(&bounded_read(&path, 64 * 1024)?)?;
            manifest
                .screenplays
                .into_iter()
                .map(|mut source| {
                    source.path = parent.join(source.path);
                    source
                })
                .collect()
        } else {
            vec![Source {
                id: "screenplay".into(),
                path: path.to_owned(),
                source_url: None,
            }]
        };
        if sources.is_empty() || sources.len() > MAX_SCREENPLAYS {
            return Err(format!("Configure between 1 and {MAX_SCREENPLAYS} screenplays").into());
        }
        let mut entries = Vec::with_capacity(sources.len());
        let mut ids = BTreeSet::new();
        let mut paths = BTreeSet::new();
        for source in sources {
            if source.id.is_empty()
                || source.id.len() > 64
                || !source
                    .id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            {
                return Err(
                    "Screenplay IDs must use 1–64 ASCII letters, digits, hyphens or underscores"
                        .into(),
                );
            }
            if !ids.insert(source.id.clone()) {
                return Err(format!("Duplicate screenplay ID '{}'", source.id).into());
            }
            let path = source
                .path
                .canonicalize()
                .map_err(|error| format!("Could not open screenplay '{}': {error}", source.id))?;
            if !matches!(
                scrupulous_switcher::extension(&path).as_str(),
                "scrupulous" | "fountain" | "scrupule" | "fdx"
            ) || !path.is_file()
            {
                return Err(format!(
                    "Screenplay '{}' requires a saved .scrupulous, .fountain, .scrupule or .fdx file",
                    source.id
                )
                .into());
            }
            if !paths.insert(path.clone()) {
                return Err(format!(
                    "Screenplay '{}' refers to a file already in the library",
                    source.id
                )
                .into());
            }
            if source
                .source_url
                .as_deref()
                .is_some_and(|url| !valid_source_url(url))
            {
                return Err(format!("Source URL for '{}' must be an absolute HTTPS URL without embedded credentials", source.id).into());
            }
            let entry = Entry {
                id: source.id,
                path,
                source_url: source.source_url,
            };
            entry.load()?;
            entries.push(entry);
        }
        let revision_dir = revision_dir.map(Path::canonicalize).transpose()?;
        if revision_dir.as_ref().is_some_and(|path| !path.is_dir()) {
            return Err("MCP revision output requires an existing directory".into());
        }
        Ok(Self {
            entries,
            revision_dir,
            copies: RwLock::default(),
        })
    }

    /// Only files successfully published by this process are added to the session.
    pub fn register_copy(&self, result: &mut Value) -> Result<(), String> {
        let directory = self.revision_dir.as_deref().ok_or("Saving is disabled.")?;
        let filename = result["filename"]
            .as_str()
            .ok_or("Missing saved filename.")?;
        let preview_id = result["preview_id"].as_str().ok_or("Missing preview ID.")?;
        // The dot distinguishes generated IDs from IDs accepted in manifests.
        let id = format!("saved.{}", preview_id);
        let mut copies = self
            .copies
            .write()
            .map_err(|_| "Could not register the saved copy.")?;
        copies.entry(id.clone()).or_insert_with(|| Entry {
            id: id.clone(),
            path: directory.join(filename),
            source_url: None,
        });
        result["saved_screenplay_id"] = json!(id);
        Ok(())
    }

    pub fn all_entries(&self) -> Vec<Entry> {
        let copies = self
            .copies
            .read()
            .unwrap_or_else(|error| error.into_inner());
        self.entries
            .iter()
            .chain(copies.values())
            .cloned()
            .collect()
    }

    pub fn can_compare(&self) -> bool {
        self.entries.len() > 1 || self.revision_dir.is_some()
    }

    pub fn select(&self, id: Option<&str>) -> Result<Entry, String> {
        let mut entries = self.all_entries();
        match id {
            Some(id) => entries
                .into_iter()
                .find(|entry| entry.id == id)
                .ok_or_else(|| {
                    "Unknown screenplay_id. Call screenplay_list for the available IDs.".into()
                }),
            None if entries.len() == 1 => Ok(entries.remove(0)),
            None if entries.is_empty() => Err("No screenplays are available. Create and save a draft or configure an existing file.".into()),
            None => {
                Err("Provide a screenplay_id from screenplay_list to select a screenplay.".into())
            }
        }
    }

    pub fn has_sources(&self) -> bool {
        self.entries.iter().any(|entry| entry.source_url.is_some())
    }

    pub fn list(&self) -> Value {
        let screenplays: Vec<_> = self
            .all_entries()
            .iter()
            .map(|entry| match entry.load() {
                Ok(document) => json!({
                    "screenplay_id": entry.id,
                    "title": entry.title(&document),
                    "scene_count": document.scene_numbers().len(),
                    "source_url": entry.source_url,
                    "available": true,
                    "format": scrupulous_switcher::extension(&entry.path),
                    "session_copy": entry.id.starts_with("saved."),
                }),
                Err(_) => json!({"screenplay_id": entry.id, "available": false}),
            })
            .collect();
        json!({"screenplays": screenplays, "can_save_revisions": self.revision_dir.is_some()})
    }
}

impl Entry {
    fn read(&self) -> Result<Vec<u8>, String> {
        if !fs::symlink_metadata(&self.path).is_ok_and(|metadata| metadata.is_file()) {
            return Err(format!(
                "Screenplay '{}' is unavailable. Restore the configured file or restart the MCP server.",
                self.id
            ));
        }
        bounded_read(&self.path, MAX_FILE_BYTES).map_err(|_| {
            format!(
                "Could not read screenplay '{}'. Check its file permissions and size.",
                self.id
            )
        })
    }

    fn decode(&self, bytes: &[u8]) -> Result<Document, String> {
        use scrupulous_switcher::{ImportFormat, decode, decode_format, extension};
        let imported = match extension(&self.path).as_str() {
            "fountain" => decode_format(ImportFormat::Fountain, bytes),
            "scrupule" => decode_format(ImportFormat::Scruple, bytes),
            "fdx" => decode_format(ImportFormat::FinalDraft, bytes),
            _ => decode(&self.path, bytes),
        };
        let document = imported
            .ok()
            .filter(|document| document.kind == DocumentKind::Screenplay)
            .ok_or_else(|| format!("Screenplay '{}' is not a valid saved screenplay.", self.id))?;
        Ok(document)
    }

    pub fn load(&self) -> Result<Document, String> {
        self.decode(&self.read()?)
    }

    pub fn snapshot(&self) -> Result<(Document, String), String> {
        let bytes = self.read()?;
        Ok((self.decode(&bytes)?, digest(&bytes)))
    }

    pub fn title<'a>(&'a self, document: &'a Document) -> &'a str {
        let title = document.title_page.title.trim();
        if title.is_empty() { &self.id } else { title }
    }
}

fn valid_source_url(url: &str) -> bool {
    url.len() <= 2048
        && url.parse::<axum::http::Uri>().is_ok_and(|uri| {
            uri.scheme_str() == Some("https")
                && uri
                    .authority()
                    .is_some_and(|authority| !authority.as_str().contains('@'))
        })
}
