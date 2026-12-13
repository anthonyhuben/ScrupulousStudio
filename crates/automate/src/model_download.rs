//! Download and publish verified model files for local inference.
use sha2::{Digest, Sha256};
use std::{
    error::Error,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

#[derive(Clone, Copy)]
pub(crate) struct ModelFile {
    pub name: &'static str,
    pub url: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

pub(crate) fn agent() -> ureq::Agent {
    let timeout = Some(Duration::from_secs(20));
    ureq::Agent::config_builder()
        .https_only(true)
        .timeout_resolve(timeout)
        .timeout_connect(timeout)
        .timeout_recv_response(timeout)
        .timeout_per_read(timeout)
        .build()
        .into()
}

pub(crate) fn open_model_folder(cache_dir: &Path) -> Result<(), String> {
    if !cache_dir.is_dir() {
        return Err("The model folder is missing.".into());
    }
    let opener = match std::env::consts::OS {
        "macos" => "/usr/bin/open",
        "windows" => "explorer.exe",
        _ => "xdg-open",
    };
    let mut child = Command::new(opener)
        .arg(cache_dir)
        .spawn()
        .map_err(|error| format!("Could not open the model folder. {error}"))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

impl ModelFile {
    pub fn path(&self, cache_dir: &Path) -> PathBuf {
        cache_dir.join(self.name)
    }

    pub fn is_cached(&self, cache_dir: &Path) -> bool {
        fs::metadata(self.path(cache_dir))
            .is_ok_and(|metadata| metadata.is_file() && metadata.len() == self.bytes)
    }

    pub fn download(
        &self,
        cache_dir: &Path,
        agent: &ureq::Agent,
        cancelled: &AtomicBool,
        progress: &impl Fn(u64),
    ) -> Result<(), Box<dyn Error>> {
        check_cancel(cancelled)?;
        let mut response = agent.get(self.url).call()?;
        self.store(
            cache_dir,
            response.body_mut().as_reader(),
            cancelled,
            progress,
        )
    }

    fn store(
        &self,
        cache_dir: &Path,
        input: impl Read,
        cancelled: &AtomicBool,
        progress: &impl Fn(u64),
    ) -> Result<(), Box<dyn Error>> {
        let mut reader = input.take(self.bytes + 1);
        let mut staging = tempfile::NamedTempFile::new_in(cache_dir)?;
        let mut digest = Sha256::new();
        let mut buffer = vec![0; 1024 * 1024];
        let mut received = 0;
        let mut last_report = Instant::now();
        loop {
            check_cancel(cancelled)?;
            let count = reader.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            received += count as u64;
            if received > self.bytes {
                return Err("The download exceeds the expected model file size.".into());
            }
            staging.write_all(&buffer[..count])?;
            digest.update(&buffer[..count]);
            if last_report.elapsed() >= Duration::from_millis(150) {
                progress(received);
                last_report = Instant::now();
            }
        }
        check_cancel(cancelled)?;
        if received != self.bytes || lowercase_hex(&digest.finalize()) != self.sha256 {
            return Err("The downloaded model file failed its integrity check. Try again.".into());
        }
        staging.as_file().sync_all()?;
        check_cancel(cancelled)?;
        staging.persist(self.path(cache_dir))?;
        progress(received);
        Ok(())
    }
}

fn lowercase_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(64);
    for &byte in bytes {
        encoded.push(char::from(HEX[(byte >> 4) as usize]));
        encoded.push(char::from(HEX[(byte & 0x0f) as usize]));
    }
    encoded
}

fn check_cancel(cancelled: &AtomicBool) -> Result<(), Box<dyn Error>> {
    if cancelled.load(Ordering::Relaxed) {
        return Err("Download cancelled.".into());
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const FIXTURE: ModelFile = ModelFile {
        name: "fixture.gguf",
        url: "https://example.test/fixture.gguf",
        bytes: 3,
        sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    };

    #[test]
    fn verified_model_is_published_and_reused() {
        let dir = tempfile::tempdir().unwrap();
        let received = std::cell::Cell::new(0);
        FIXTURE
            .store(dir.path(), &b"abc"[..], &AtomicBool::new(false), &|bytes| {
                received.set(bytes)
            })
            .unwrap();
        assert_eq!(received.get(), FIXTURE.bytes);
        assert_eq!(fs::read(FIXTURE.path(dir.path())).unwrap(), b"abc");
        assert!(FIXTURE.is_cached(dir.path()));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn corrupt_truncated_and_oversized_models_leave_no_cache_file() {
        let dir = tempfile::tempdir().unwrap();
        for bytes in [b"bad".as_slice(), b"ab", b"abcd"] {
            assert!(
                FIXTURE
                    .store(dir.path(), bytes, &AtomicBool::new(false), &|_| {})
                    .is_err()
            );
            assert!(!FIXTURE.is_cached(dir.path()));
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        }
    }

    #[test]
    fn cancellation_during_the_transfer_discards_staging() {
        let dir = tempfile::tempdir().unwrap();
        let cancelled = AtomicBool::new(false);
        struct CancelOnRead<'a, R>(&'a AtomicBool, R);
        impl<R: Read> Read for CancelOnRead<'_, R> {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                self.0.store(true, Ordering::Relaxed);
                self.1.read(buf)
            }
        }
        assert!(
            FIXTURE
                .store(
                    dir.path(),
                    CancelOnRead(&cancelled, &b"abc"[..]),
                    &cancelled,
                    &|_| {}
                )
                .is_err()
        );
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
