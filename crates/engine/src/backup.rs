//! Per-screenplay rolling backup storage.
use crate::{Error, Result, io::atomic_write};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

const SAVED_BACKUP_LIMIT: usize = 30;
const AUTOSAVE_BACKUP_LIMIT: usize = 30;
const BACKUP_BYTES_LIMIT: u64 = 256 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackupKind {
    Saved,
    Autosave,
}

impl BackupKind {
    fn prefix(self) -> &'static str {
        match self {
            Self::Saved => "saved",
            Self::Autosave => "autosave",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Saved => "Before save",
            Self::Autosave => "Autosave",
        }
    }

    fn limit(self) -> usize {
        match self {
            Self::Saved => SAVED_BACKUP_LIMIT,
            Self::Autosave => AUTOSAVE_BACKUP_LIMIT,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupEntry {
    pub path: PathBuf,
    pub kind: BackupKind,
    /// Unix time in nanoseconds, kept in the filename for stable ordering.
    pub timestamp_nanos: u128,
    pub bytes: u64,
}

#[derive(Clone, Debug)]
pub struct BackupVault {
    root: PathBuf,
}

impl BackupVault {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn list(&self, screenplay: &Path) -> Result<Vec<BackupEntry>> {
        let folder = self.screenplay_folder(screenplay);
        if !folder.exists() {
            return Ok(Vec::new());
        }
        self.check_owner(screenplay, &folder)?;
        let mut entries = Vec::new();
        for item in fs::read_dir(&folder)? {
            let item = item?;
            let path = item.path();
            if !path.is_file() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let Some((kind, timestamp_nanos)) = parse_backup_name(name) else {
                continue;
            };
            entries.push(BackupEntry {
                bytes: item.metadata()?.len(),
                path,
                kind,
                timestamp_nanos,
            });
        }
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.timestamp_nanos));
        Ok(entries)
    }

    /// Copies an existing screenplay before it is overwritten. No backup is created for a new file.
    pub fn capture_before_save(&self, screenplay: &Path) -> Result<Option<BackupEntry>> {
        if !screenplay.is_file() {
            return Ok(None);
        }
        let max_bytes = scrupulous_switcher::max_input_bytes(screenplay);
        let mut bytes = Vec::new();
        fs::File::open(screenplay)?
            .take(max_bytes as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > max_bytes {
            return Err(Error::Invalid(format!(
                "Cannot back up a screenplay larger than {} MiB",
                max_bytes / (1024 * 1024)
            )));
        }
        self.capture(screenplay, BackupKind::Saved, &bytes)
            .map(Some)
    }

    /// Stores the encoded current document as an autosave restore point.
    pub fn capture_autosave(&self, screenplay: &Path, bytes: &[u8]) -> Result<BackupEntry> {
        let entry = self.capture(screenplay, BackupKind::Autosave, bytes)?;
        self.prune(screenplay);
        Ok(entry)
    }

    /// Restores a listed backup after first preserving the current on-disk file.
    pub fn restore(&self, screenplay: &Path, backup: &Path) -> Result<()> {
        let entries = self.list(screenplay)?;
        if !entries.iter().any(|entry| entry.path == backup) {
            return Err(Error::Invalid(
                "Selected file is not a backup of this screenplay".into(),
            ));
        }
        let max_bytes = scrupulous_switcher::max_input_bytes(screenplay);
        let mut bytes = Vec::new();
        fs::File::open(backup)?
            .take(max_bytes as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > max_bytes {
            return Err(Error::Invalid(
                "Selected backup exceeds the screenplay size limit".into(),
            ));
        }
        scrupulous_switcher::decode(screenplay, &bytes)?;
        let _ = self.capture_before_save(screenplay)?;
        atomic_write(screenplay, &bytes)?;
        self.prune(screenplay);
        Ok(())
    }

    fn capture(&self, screenplay: &Path, kind: BackupKind, bytes: &[u8]) -> Result<BackupEntry> {
        let max_bytes = scrupulous_switcher::max_input_bytes(screenplay);
        if bytes.len() > max_bytes {
            return Err(Error::Invalid(format!(
                "Cannot store a screenplay larger than {} MiB in the Backup Vault",
                max_bytes / (1024 * 1024)
            )));
        }
        let folder = self.screenplay_folder(screenplay);
        fs::create_dir_all(&folder)?;
        self.write_owner(screenplay, &folder)?;

        let extension = screenplay
            .extension()
            .and_then(|extension| extension.to_str())
            .filter(|extension| !extension.is_empty())
            .unwrap_or("scrupulous");
        let mut timestamp_nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| Error::Invalid(error.to_string()))?
            .as_nanos();
        let mut path = folder.join(format!("{}-{timestamp_nanos}.{extension}", kind.prefix()));
        while path.exists() {
            timestamp_nanos += 1;
            path = folder.join(format!("{}-{timestamp_nanos}.{extension}", kind.prefix()));
        }
        atomic_write(&path, bytes)?;
        let entry = BackupEntry {
            path,
            kind,
            timestamp_nanos,
            bytes: bytes.len() as u64,
        };
        Ok(entry)
    }

    pub fn prune(&self, screenplay: &Path) {
        let Ok(entries) = self.list(screenplay) else {
            return;
        };
        for kind in [BackupKind::Saved, BackupKind::Autosave] {
            let mut matching: Vec<_> = entries.iter().filter(|entry| entry.kind == kind).collect();
            matching.sort_by_key(|entry| std::cmp::Reverse(entry.timestamp_nanos));
            for old in matching.into_iter().skip(kind.limit()) {
                let _ = fs::remove_file(&old.path);
            }
        }
        let Ok(mut remaining) = self.list(screenplay) else {
            return;
        };
        remaining.sort_by_key(|entry| entry.timestamp_nanos);
        let mut total: u64 = remaining.iter().map(|entry| entry.bytes).sum();
        for entry in remaining {
            if total <= BACKUP_BYTES_LIMIT {
                break;
            }
            if fs::remove_file(&entry.path).is_ok() {
                total = total.saturating_sub(entry.bytes);
            }
        }
    }

    fn screenplay_folder(&self, screenplay: &Path) -> PathBuf {
        let identity = fs::canonicalize(screenplay).unwrap_or_else(|_| screenplay.to_path_buf());
        let identity = identity.to_string_lossy();
        let file_stem = screenplay
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("screenplay");
        let safe_stem: String = file_stem
            .chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() || matches!(character, '-' | '_') {
                    character
                } else {
                    '_'
                }
            })
            .take(48)
            .collect();
        let fingerprint = path_fingerprint(identity.as_bytes());
        self.root.join(format!("{safe_stem}-{fingerprint:032x}"))
    }

    fn check_owner(&self, screenplay: &Path, folder: &Path) -> Result<()> {
        let owner = folder.join("screenplay-path.txt");
        if !owner.exists() {
            return Ok(());
        }
        let stored = fs::read_to_string(owner)?;
        let actual = fs::canonicalize(screenplay).unwrap_or_else(|_| screenplay.to_path_buf());
        if stored != actual.to_string_lossy().as_ref() {
            return Err(Error::Invalid(
                "Backup vault path fingerprint collision".into(),
            ));
        }
        Ok(())
    }

    fn write_owner(&self, screenplay: &Path, folder: &Path) -> Result<()> {
        let owner = folder.join("screenplay-path.txt");
        let actual = fs::canonicalize(screenplay).unwrap_or_else(|_| screenplay.to_path_buf());
        if owner.exists() {
            return self.check_owner(screenplay, folder);
        }
        atomic_write(&owner, actual.to_string_lossy().as_bytes())?;
        Ok(())
    }
}

fn parse_backup_name(name: &str) -> Option<(BackupKind, u128)> {
    let (kind, suffix) = if let Some(suffix) = name.strip_prefix("saved-") {
        (BackupKind::Saved, suffix)
    } else {
        let suffix = name.strip_prefix("autosave-")?;
        (BackupKind::Autosave, suffix)
    };
    let (timestamp, extension) = suffix.rsplit_once('.')?;
    if extension.is_empty() {
        return None;
    }
    Some((kind, timestamp.parse().ok()?))
}

fn path_fingerprint(bytes: &[u8]) -> u128 {
    fn hash(bytes: &[u8], mut state: u64) -> u64 {
        for byte in bytes {
            state ^= u64::from(*byte);
            state = state.wrapping_mul(0x100000001b3);
        }
        state
    }
    let first = hash(bytes, 0xcbf29ce484222325);
    let second = hash(bytes, 0x84222325cbf29ce4);
    (u128::from(first) << 64) | u128::from(second)
}
