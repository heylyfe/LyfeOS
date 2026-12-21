use super::{load_ora, read_file_bounded, save_ora, write_atomic, FileError};
use crate::Document;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const RECOVERY_FILE: &str = "recovery.ora";
const METADATA_FILE: &str = "recovery.json";

#[derive(Clone, Debug)]
pub struct RecoveryStore {
    directory: PathBuf,
}

impl RecoveryStore {
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
        }
    }

    pub fn pending(&self) -> bool {
        self.directory.join(RECOVERY_FILE).is_file()
    }

    pub fn save(&self, document: &Document, now: SystemTime) -> Result<(), FileError> {
        fs::create_dir_all(&self.directory)?;
        save_ora(document, &self.directory.join(RECOVERY_FILE))?;
        let metadata = RecoveryMetadata {
            version: 1,
            revision: document.revision(),
            saved_unix: now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs(),
        };
        let mut bytes = serde_json::to_vec_pretty(&metadata)?;
        bytes.push(b'\n');
        write_atomic(&self.directory.join(METADATA_FILE), &bytes)
    }

    pub fn recover(&self, memory_cap: usize) -> Result<Option<Document>, FileError> {
        open_recovery(&self.directory, memory_cap)
    }

    pub fn dismiss(&self) -> Result<(), FileError> {
        for name in [RECOVERY_FILE, METADATA_FILE] {
            match fs::remove_file(self.directory.join(name)) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct RecoveryMetadata {
    version: u32,
    revision: u64,
    saved_unix: u64,
}

#[derive(Clone, Debug)]
pub struct Autosave {
    interval: Duration,
    changed_at: Option<SystemTime>,
}

impl Autosave {
    pub fn new(interval_seconds: u64) -> Self {
        Self {
            interval: Duration::from_secs(interval_seconds.clamp(1, 86_400)),
            changed_at: None,
        }
    }

    pub fn maybe_save(
        &mut self,
        document: &mut Document,
        directory: &Path,
        now: SystemTime,
    ) -> Result<bool, FileError> {
        if !document.is_changed() {
            self.changed_at = None;
            return Ok(false);
        }
        let Some(changed_at) = self.changed_at else {
            self.changed_at = Some(now);
            return Ok(false);
        };
        if now.duration_since(changed_at).unwrap_or_default() < self.interval {
            return Ok(false);
        }
        RecoveryStore::new(directory).save(document, now)?;
        document.mark_saved();
        self.changed_at = None;
        Ok(true)
    }
}

impl Default for Autosave {
    fn default() -> Self {
        Self::new(120)
    }
}

pub fn open_recovery(directory: &Path, memory_cap: usize) -> Result<Option<Document>, FileError> {
    let path = directory.join(RECOVERY_FILE);
    if !path.is_file() {
        return Ok(None);
    }
    let metadata_path = directory.join(METADATA_FILE);
    if metadata_path.is_file() {
        let metadata: RecoveryMetadata =
            serde_json::from_slice(&read_file_bounded(&metadata_path, 64 * 1024)?)?;
        if metadata.version != 1 {
            return Err(FileError(
                "unsupported recovery metadata version".to_owned(),
            ));
        }
        if metadata.revision == 0 || metadata.saved_unix == 0 {
            return Err(FileError("invalid recovery metadata values".to_owned()));
        }
    }
    load_ora(&path, memory_cap).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::find_layer_mut;
    use crate::Color;

    #[test]
    fn autosave_waits_for_the_interval_and_recovers_the_file() {
        let root = std::env::temp_dir().join(format!("sketch-recovery-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let mut document = Document::new(2, 2).unwrap();
        document
            .perform("change", |document| {
                let id = document.active_layer_id();
                find_layer_mut(&mut document.data.layers, id)
                    .unwrap()
                    .canvas_mut()
                    .unwrap()
                    .set_pixel(1, 1, Color::rgb(255, 0, 0).premultiplied());
                Ok(())
            })
            .unwrap();
        let mut autosave = Autosave::default();
        let start = UNIX_EPOCH + Duration::from_secs(1_000);
        assert!(!autosave.maybe_save(&mut document, &root, start).unwrap());
        document
            .perform("another change", |document| {
                let id = document.active_layer_id();
                find_layer_mut(&mut document.data.layers, id)
                    .unwrap()
                    .canvas_mut()
                    .unwrap()
                    .set_pixel(0, 0, Color::rgb(0, 0, 255).premultiplied());
                Ok(())
            })
            .unwrap();
        assert!(!autosave
            .maybe_save(&mut document, &root, start + Duration::from_secs(60))
            .unwrap());
        assert!(!autosave
            .maybe_save(&mut document, &root, start + Duration::from_secs(119))
            .unwrap());
        assert!(autosave
            .maybe_save(&mut document, &root, start + Duration::from_secs(120))
            .unwrap());
        assert!(root.join(RECOVERY_FILE).is_file());
        assert!(root.join(METADATA_FILE).is_file());
        assert!(!document.is_changed());
        let recovered = open_recovery(&root, crate::DEFAULT_MEMORY_CAP)
            .unwrap()
            .unwrap();
        assert_eq!(
            recovered
                .active_layer()
                .unwrap()
                .canvas()
                .unwrap()
                .pixel(1, 1),
            [255, 0, 0, 255]
        );
        assert_eq!(
            recovered
                .active_layer()
                .unwrap()
                .canvas()
                .unwrap()
                .pixel(0, 0),
            [0, 0, 255, 255]
        );
        RecoveryStore::new(&root).dismiss().unwrap();
        assert!(!RecoveryStore::new(&root).pending());
        fs::remove_dir_all(root).unwrap();
    }
}
