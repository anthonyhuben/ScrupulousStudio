//! The optional desktop model for short factual answers.
use super::{
    model::WritingModel,
    worker::{self, Request},
};
use crate::model_download;
use scrupulous_studio_ui::QuickQueryProvider;
use std::{fs, path::PathBuf, sync::atomic::AtomicBool};

pub struct QuickQueryModel {
    cache_dir: PathBuf,
    preference: PathBuf,
}

impl QuickQueryModel {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            cache_dir: data_dir.join("models/quick-query"),
            preference: data_dir.join("quick-query.json"),
        }
    }
}

impl QuickQueryProvider for QuickQueryModel {
    fn enabled(&self) -> bool {
        fs::read(&self.preference)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or(false)
    }

    fn set_enabled(&self, enabled: bool) -> Result<(), String> {
        if let Some(parent) = self.preference.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let bytes = if enabled {
            b"true".as_slice()
        } else {
            b"false"
        };
        scrupulous_studio_engine::io::atomic_write(&self.preference, bytes)
            .map_err(|error| error.to_string())
    }

    fn installed(&self) -> bool {
        WritingModel::QuickQuery.file().is_cached(&self.cache_dir)
    }

    fn download_size(&self) -> u64 {
        WritingModel::QuickQuery.file().bytes
    }

    fn download(
        &self,
        cancelled: &AtomicBool,
        progress: &(dyn Fn(u64) + Sync),
    ) -> Result<(), String> {
        if !self.enabled() {
            return Err("Enable the Quick Query model first.".into());
        }
        if self.installed() {
            return Ok(());
        }
        fs::create_dir_all(&self.cache_dir).map_err(|error| error.to_string())?;
        WritingModel::QuickQuery
            .file()
            .download(
                &self.cache_dir,
                &model_download::agent(),
                cancelled,
                &progress,
            )
            .map_err(|error| error.to_string())
    }

    fn answer(&self, question: String, cancelled: &AtomicBool) -> Result<Option<String>, String> {
        if !self.enabled() || !self.installed() {
            return Err("Enable and download the Quick Query model first.".into());
        }
        let output = worker::generate(
            &self.cache_dir,
            WritingModel::QuickQuery,
            Request::Fact(question),
            false,
            cancelled,
            |_| {},
        )?
        .first;
        if output.reached_limit {
            return Ok(None);
        }
        Ok(serde_json::from_str::<Option<String>>(&output.text)
            .ok()
            .flatten()
            .filter(|answer| !answer.trim().is_empty()))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn opt_in_is_persisted_without_installing_a_model() {
        let dir = tempfile::tempdir().unwrap();
        let model = QuickQueryModel::new(dir.path().into());
        assert!(!model.enabled());
        assert!(!model.installed());
        assert!(model.download(&AtomicBool::new(false), &|_| {}).is_err());
        assert!(!model.cache_dir.exists());

        model.set_enabled(true).unwrap();
        let reopened = QuickQueryModel::new(dir.path().into());
        assert!(reopened.enabled());
        assert!(!reopened.cache_dir.exists());
        reopened.set_enabled(false).unwrap();
        assert!(!model.enabled());
    }
}
