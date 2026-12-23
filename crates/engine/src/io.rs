//! Bounded reads and durable saves. A failed save never deletes the existing document.
use crate::{Error, Result, Session};
use scrupulous_studio_doc::{Document, WriterPreferences, emphasis};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
pub fn read(path: &Path) -> Result<Document> {
    read_with_adaptive_document_extension(path, false)
}

pub fn read_with_adaptive_document_extension(
    path: &Path,
    adaptive_document_extension: bool,
) -> Result<Document> {
    if path.is_dir() {
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.to_ascii_lowercase().ends_with(".scriptcraft-media"))
        {
            return Err(Error::Invalid(
                "Legacy .scriptcraft-media projects are not supported.".into(),
            ));
        }
        return Ok(scrupulous_switcher::scrivener::read_path(path)?);
    }
    let mut bytes = Vec::new();
    let max_bytes = scrupulous_switcher::max_input_bytes_with_adaptive_document_extension(
        path,
        adaptive_document_extension,
    );
    File::open(path)?
        .take(max_bytes as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > max_bytes {
        return Err(Error::Invalid(format!(
            "File exceeds {} MiB limit",
            max_bytes / (1024 * 1024)
        )));
    }
    Ok(
        scrupulous_switcher::decode_with_adaptive_document_extension(
            path,
            &bytes,
            adaptive_document_extension,
        )?,
    )
}
pub fn write(path: &Path, document: &Document) -> Result<()> {
    // Finish conversion and validation before opening an output file.
    let bytes = scrupulous_switcher::encode_export(path, document)?;
    atomic_write(path, &bytes)
}
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let name = path
        .file_name()
        .ok_or_else(|| Error::Invalid("Output path has no filename".into()))?
        .to_string_lossy();
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| Error::Invalid(e.to_string()))?
        .as_nanos();
    // Create the temporary file beside the destination so replacement can use a rename
    // on the same filesystem after the bytes have been written and synced.
    let temp = parent.join(format!(".{name}.{}.{}.tmp", std::process::id(), nonce));
    let result = (|| -> Result<()> {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        if let Ok(meta) = fs::metadata(path) {
            fs::set_permissions(&temp, meta.permissions())?;
        }
        fs::rename(&temp, path)?;
        #[cfg(unix)]
        {
            if let Ok(dir) = File::open(parent) {
                let _ = dir.sync_all();
            }
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}
impl Session {
    /// Opens an external script using the writer's import typography preference.
    /// Native documents and recovery files retain their saved text.
    pub fn open_with_smart_quotes(path: &Path, smart_quotes: bool) -> Result<Self> {
        Self::open_with_import_preferences(path, smart_quotes, false)
    }

    /// Opens an external script using the writer's import typography and format-detection preferences.
    pub fn open_with_import_preferences(
        path: &Path,
        smart_quotes: bool,
        adaptive_document_extension: bool,
    ) -> Result<Self> {
        let mut session =
            Self::open_with_adaptive_document_extension(path, adaptive_document_extension)?;
        if is_external_document(path) {
            session.normalize_imported_apostrophes(smart_quotes)?;
        }
        Ok(session)
    }

    /// Converts imported straight apostrophes without changing character-based text offsets.
    pub fn normalize_imported_apostrophes(&mut self, smart_quotes: bool) -> Result<()> {
        if !smart_quotes {
            return Ok(());
        }
        let mut document = self.document.clone();
        scrupulous_switcher::typography::normalize_apostrophes(&mut document)?;
        if document != self.document {
            self.document = document;
            self.refresh();
        }
        Ok(())
    }

    /// Normalizes imported screenplay formatting before the session enters the workspace.
    pub fn normalize_imported_formatting(&mut self, preferences: &WriterPreferences) -> Result<()> {
        if !self.document.kind.is_screenplay() {
            return self.normalize_imported_apostrophes(preferences.smart_quotes);
        }
        let mut document = self.document.clone();
        if preferences.smart_quotes {
            scrupulous_switcher::typography::normalize_apostrophes(&mut document)?;
        }
        scrupulous_switcher::typography::normalize_sentence_spacing(
            &mut document,
            preferences.sentence_spacing,
        )?;
        emphasis::normalize_scene_headings(&mut document, preferences);
        document.validate()?;
        if document != self.document {
            if self.cursor_position.is_some() {
                self.cursor_position = document.saved_cursor_position;
            }
            self.document = document;
            self.refresh();
        }
        Ok(())
    }

    pub fn open(path: &Path) -> Result<Self> {
        Self::open_with_adaptive_document_extension(path, false)
    }

    pub fn open_with_adaptive_document_extension(
        path: &Path,
        adaptive_document_extension: bool,
    ) -> Result<Self> {
        let mut document =
            read_with_adaptive_document_extension(path, adaptive_document_extension)?;
        document.rebuild_script_dictionary();
        let mut s = Self::new(document)?;
        let extension = scrupulous_switcher::extension(path);
        if !scrupulous_switcher::is_native_document_extension(&extension) {
            s.set_import_page_goal();
        }
        if scrupulous_switcher::is_native_document_extension(&extension)
            || matches!(extension.as_str(), "fdx" | "xml")
        {
            s.path = Some(path.to_path_buf());
        }
        Ok(s)
    }

    /// Defaults to the imported length when the source has no explicit page goal.
    pub fn set_import_page_goal(&mut self) {
        if !self
            .document
            .fdx_source
            .as_ref()
            .is_some_and(|source| source.has_page_goal)
        {
            self.document.page_goal = self.layout.pages.len().max(1);
        }
    }
    pub fn save(&mut self, path: &Path) -> Result<()> {
        self.save_inner(path, None)
    }

    /// Saves after preserving the current on-disk file in a rolling backup vault.
    pub fn save_with_backup(&mut self, path: &Path, vault_root: &Path) -> Result<()> {
        self.save_inner(path, Some(vault_root))
    }

    fn save_inner(&mut self, path: &Path, vault_root: Option<&Path>) -> Result<()> {
        if !matches!(
            scrupulous_switcher::extension(path).as_str(),
            "scrupulous"
                | "scrupulous-deck"
                | "scrupulous-board"
                | "scrupulous-subs"
                | "fdx"
                | "xml"
        ) {
            return Err(Error::Invalid(
                "Save as a .scrupulous family file, .fdx, or .xml; use Export for other formats"
                    .into(),
            ));
        }
        let mut to_save = self.document_with_cursor_position();
        to_save.rebuild_script_dictionary();
        let bytes = scrupulous_switcher::encode(path, &to_save)?;
        // Reopen the encoded bytes before replacing the saved file. The reopened model
        // becomes the session checkpoint and carries fresh source bindings for FDX edits.
        let saved = scrupulous_switcher::decode(path, &bytes)?;
        let vault = if to_save.kind == scrupulous_studio_doc::DocumentKind::Screenplay {
            vault_root.map(crate::backup::BackupVault::new)
        } else {
            None
        };
        let backup = vault
            .as_ref()
            .map(|vault| vault.capture_before_save(path))
            .transpose()?
            .flatten();
        if let Err(error) = atomic_write(path, &bytes) {
            if let Some(backup) = backup {
                let _ = fs::remove_file(backup.path);
            }
            return Err(error);
        }
        if let Some(vault) = &vault {
            vault.prune(path);
        }
        self.document = saved;
        self.layout = scrupulous_studio_layout::paginate(&self.document);
        self.path = Some(path.to_path_buf());
        self.checkpoint();
        Ok(())
    }
}

pub fn is_external_document(path: &Path) -> bool {
    let extension = scrupulous_switcher::extension(path);
    !scrupulous_switcher::is_native_document_extension(&extension)
        && !matches!(extension.as_str(), "json" | "scrupulous-recovery")
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn imported_apostrophes_preserve_fdx_runs_revisions_and_character_offsets() {
        let xml = r#"<FinalDraft DocumentType="Script"><Content><Paragraph Type="Action"><Text>Élise's </Text><Text Style="Italic">quiet entrance</Text><Text> doesn't go unnoticed. It’s the '90s.</Text></Paragraph><Paragraph Type="Character"><Text>O'NEIL</Text></Paragraph></Content></FinalDraft>"#;
        let mut document = scrupulous_switcher::fdx::read(xml).unwrap();
        document.title_page.title = "Élise's Story".into();
        document.title_page.author = "Pat O'Neil".into();
        document
            .character_genders
            .insert("O'NEIL".into(), scrupulous_studio_doc::Gender::Men);
        *document
            .smart_types
            .list_mut(scrupulous_studio_doc::SmartCategory::Characters) =
            vec!["O'NEIL".into(), "O’NEIL".into()];
        document.standard_revision_sets().unwrap();
        let paragraph = &mut document.paragraphs[0];
        paragraph.revision_ranges = vec![scrupulous_studio_doc::RevisionRange {
            start: 8,
            end: 22,
            revision: document.revisions[0].id,
        }];
        document.locked_pages = vec![scrupulous_studio_doc::LockedPage {
            paragraph: paragraph.id,
            offset: paragraph.text.chars().count(),
            label: "1".into(),
            level: 0,
        }];
        let original = document.clone();
        let mut session = Session::new(document).unwrap();
        session.normalize_imported_apostrophes(false).unwrap();
        assert_eq!(session.document, original);
        assert!(!session.dirty());
        session.normalize_imported_apostrophes(true).unwrap();
        assert_eq!(
            session.document.paragraphs[0].text,
            "Élise’s quiet entrance doesn’t go unnoticed. It’s the ’90s."
        );
        assert_eq!(session.document.title_page.title, "Élise’s Story");
        assert_eq!(session.document.title_page.author, "Pat O’Neil");
        assert_eq!(session.document.paragraphs[1].text, "O’NEIL");
        assert_eq!(
            session.document.character_genders.get("O’NEIL"),
            Some(&scrupulous_studio_doc::Gender::Men)
        );
        assert_eq!(
            session
                .document
                .smart_types
                .list(scrupulous_studio_doc::SmartCategory::Characters),
            &["O’NEIL"]
        );
        assert_eq!(
            session.document.paragraphs[0].revision_ranges,
            original.paragraphs[0].revision_ranges
        );
        assert_eq!(session.document.locked_pages, original.locked_pages);
        assert_eq!(session.saved_document(), &original);
        assert!(session.dirty());
        assert!(
            session
                .layout
                .pages
                .iter()
                .flat_map(|p| &p.lines)
                .any(|line| {
                    line.text.contains("Élise’s") && line.text.contains("doesn’t")
                })
        );

        let out = scrupulous_switcher::fdx::write(&session.document).unwrap();
        let middle = out.find(">quiet entrance</Text>").unwrap();
        let start = out[..middle].rfind("<Text ").unwrap();
        assert!(out[start..middle].contains("Style=\"Italic\""));
        let reopened = scrupulous_switcher::fdx::read(&out).unwrap();
        assert_eq!(reopened.paragraphs, session.document.paragraphs);
        assert_eq!(reopened.title_page, session.document.title_page);
        assert_eq!(reopened.locked_pages, session.document.locked_pages);

        let normalized = session.document.clone();
        let generation = session.generation;
        session.normalize_imported_apostrophes(true).unwrap();
        assert_eq!(session.document, normalized);
        assert_eq!(session.generation, generation);
    }

    #[test]
    fn open_import_apostrophes_respect_preferences_and_preserve_native_text_and_source_file() {
        let dir = std::env::temp_dir().join(format!(
            "scrupulous-studio-import-apostrophes-{}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("import.fountain");
        let source = b"Title: Pat's Story\n\n!Pat doesn't leave.\n";
        fs::write(&path, source).unwrap();
        for enabled in [false, true] {
            let session = Session::open_with_smart_quotes(&path, enabled).unwrap();
            assert_eq!(
                session.document.paragraphs[0].text,
                if enabled {
                    "Pat doesn’t leave."
                } else {
                    "Pat doesn't leave."
                }
            );
            assert_eq!(
                session.document.title_page.title,
                if enabled {
                    "Pat’s Story"
                } else {
                    "Pat's Story"
                }
            );
            assert_eq!(fs::read(&path).unwrap(), source);
        }
        let original = Session::open(&path).unwrap().document;
        for extension in ["scrupulous", "json", "scrupulous-recovery"] {
            let native = dir.join(format!("native.{extension}"));
            fs::write(
                &native,
                scrupulous_switcher::encode(&native, &original).unwrap(),
            )
            .unwrap();
            let session = Session::open_with_smart_quotes(&native, true).unwrap();
            assert_eq!(session.document.paragraphs, original.paragraphs);
            assert_eq!(session.document.title_page, original.title_page);
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn final_draft_13_opens_and_saves_the_native_cursor_and_page_goal() {
        let directory =
            std::env::temp_dir().join(format!("scrupulous-fdx13-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let path = directory.join("script.fdx");
        fs::write(
            &path,
            r#"<FinalDraft DocumentType="Script" Version="6">
              <Content><Paragraph Type="Action"><Text>A😀B</Text></Paragraph></Content>
              <TargetScriptLength>88</TargetScriptLength>
              <TextState Selection="3,3"/>
            </FinalDraft>"#,
        )
        .unwrap();
        let mut session = Session::open(&path).unwrap();
        let id = session.document.paragraphs[0].id;
        assert_eq!(session.document.page_goal, 88);
        assert_eq!(
            session.cursor_position(),
            Some(scrupulous_studio_doc::SavedCursorPosition {
                paragraph: id,
                offset: 2
            })
        );
        session.set_cursor_position(Some(scrupulous_studio_doc::SavedCursorPosition {
            paragraph: id,
            offset: 1,
        }));
        session.save(&path).unwrap();
        let saved = fs::read_to_string(&path).unwrap();
        assert!(saved.contains(r#"Selection="1,1""#));
        assert!(saved.contains("<TargetScriptLength>88</TargetScriptLength>"));
        assert_eq!(Session::open(&path).unwrap().document.page_goal, 88);
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn fdx_open_edit_save_keeps_path_and_reopens_all_data() {
        let dir = std::env::temp_dir().join(format!(
            "scrupulous-studio-native-fdx-{}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("native.fdx");
        fs::write(&path, crate::sample::FDX).unwrap();
        let mut s = Session::open(&path).unwrap();
        assert_eq!(s.path.as_deref(), Some(path.as_path()));
        // The sample declares a target length in its FDX source.
        assert_eq!(s.document.page_goal, 120);
        let id = s.document.paragraphs[1].id;
        s.execute(crate::Command::SetText {
            id,
            text: "A new breeze stirs the clearing.".into(),
        })
        .unwrap();
        s.execute(crate::Command::AddNote {
            paragraph: id,
            text: "Keep the revised image.".into(),
        })
        .unwrap();
        s.save(&path).unwrap();
        assert!(!s.dirty());
        assert_eq!(Session::open(&path).unwrap().document, s.document);
        assert!(fs::read_to_string(&path).unwrap().contains("<FinalDraft"));
        let saved = fs::read(&path).unwrap();
        s.document.next_id = 0;
        assert!(s.save(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), saved);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn failed_write_preserves_original_and_success_round_trips() {
        let dir =
            std::env::temp_dir().join(format!("scrupulous-studio-save-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("draft.scrupulous");
        let mut s = Session::sample().unwrap();
        s.save(&p).unwrap();
        let original = fs::read(&p).unwrap();
        let mut bad = s.document.clone();
        bad.next_id = 0;
        assert!(write(&p, &bad).is_err());
        assert_eq!(fs::read(&p).unwrap(), original);
        assert_eq!(Session::open(&p).unwrap().document, s.document);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn cursor_position_is_transient_until_save_and_does_not_affect_undo_or_dirty_state() {
        let dir = std::env::temp_dir().join(format!(
            "scrupulous-studio-cursor-persistence-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("cursor.scrupulous");
        let mut session = Session::blank();
        let original = session.document.clone();
        session
            .execute(crate::Command::SetText {
                id: 1,
                text: "A line of text.".into(),
            })
            .unwrap();
        let edited = session.document.clone();
        let position = scrupulous_studio_doc::SavedCursorPosition {
            paragraph: 1,
            offset: 15,
        };
        session.set_cursor_position(Some(position));
        assert_eq!(session.document, edited);
        assert_eq!(
            session
                .document_with_cursor_position()
                .saved_cursor_position,
            Some(position)
        );
        assert!(session.dirty());
        assert!(session.undo());
        assert_eq!(session.document, original);
        assert!(!session.dirty());
        assert!(session.redo());
        assert!(session.dirty());

        session.save(&path).unwrap();
        assert!(!session.dirty());
        assert_eq!(session.document.saved_cursor_position, Some(position));
        assert_eq!(read(&path).unwrap().saved_cursor_position, Some(position));
        fs::remove_dir_all(dir).unwrap();
    }
}
