use crate::{MediaError, Result};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

const MAX_POSITIONS: usize = 256;
const MAX_STORE_BYTES: u64 = 1024 * 1024;
const STORE_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct StoredPosition {
    path: PathBuf,
    position_ms: u64,
}

#[derive(Debug, Serialize, Deserialize)]
struct DiskPositions {
    version: u32,
    videos: Vec<StoredPosition>,
}

#[derive(Debug, Default)]
pub struct PositionStore {
    path: Option<PathBuf>,
    videos: Vec<StoredPosition>,
    dirty: bool,
}

impl PositionStore {
    pub fn load(path: PathBuf) -> Result<Self> {
        let metadata = match std::fs::metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self {
                    path: Some(path),
                    ..Self::default()
                });
            }
            Err(error) => return Err(error.into()),
        };
        if metadata.len() > MAX_STORE_BYTES {
            return Err(MediaError::new("video position store exceeds 1 MiB"));
        }
        let bytes = std::fs::read(&path)?;
        let stored: DiskPositions = serde_json::from_slice(&bytes)?;
        if stored.version != STORE_VERSION {
            return Err(MediaError::new("unsupported video position store version"));
        }
        if stored.videos.len() > MAX_POSITIONS {
            return Err(MediaError::new("video position store has too many entries"));
        }
        for (index, entry) in stored.videos.iter().enumerate() {
            if entry.path.as_os_str().is_empty() {
                return Err(MediaError::new(
                    "video position store contains an empty path",
                ));
            }
            if stored.videos[..index]
                .iter()
                .any(|other| other.path == entry.path)
            {
                return Err(MediaError::new(
                    "video position store contains duplicate paths",
                ));
            }
        }
        Ok(Self {
            path: Some(path),
            videos: stored.videos,
            dirty: false,
        })
    }

    pub fn load_default() -> (Self, Option<String>) {
        let Some(base) = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("APPDATA"))
        else {
            return (
                Self::default(),
                Some(
                    "video positions are not being saved: no per-user folder is available"
                        .to_string(),
                ),
            );
        };
        let path = PathBuf::from(base)
            .join("LyfeOS")
            .join("Media")
            .join("positions.json");
        Self::load_or_set_aside(path)
    }

    /// Starts afresh when the file is damaged and keeps the old one beside it.
    pub fn load_or_set_aside(path: PathBuf) -> (Self, Option<String>) {
        let error = match Self::load(path.clone()) {
            Ok(store) => return (store, None),
            Err(error) => error,
        };
        let aside = path.with_extension("damaged.json");
        // A file that cannot even be read may only be busy: leave it.
        if std::fs::read(&path).is_ok() && std::fs::rename(&path, &aside).is_ok() {
            return (
                Self {
                    path: Some(path),
                    ..Self::default()
                },
                Some(format!(
                    "video positions were damaged and start afresh; the old file is {}",
                    aside.display()
                )),
            );
        }
        (
            Self::default(),
            Some(format!("video positions are not being saved: {error}")),
        )
    }

    pub fn resume(&self, path: &Path) -> Option<Duration> {
        self.videos
            .iter()
            .find(|entry| entry.path == path)
            .map(|entry| Duration::from_millis(entry.position_ms))
    }

    pub fn remember(&mut self, path: &Path, position: Duration, ended: bool) {
        let position_ms = position.as_millis().min(u128::from(u64::MAX)) as u64;
        let existing = self.videos.iter().position(|entry| entry.path == path);
        if ended || position_ms == 0 {
            if let Some(index) = existing {
                self.videos.remove(index);
                self.dirty = true;
            }
            return;
        }
        if let Some(index) = existing {
            if self.videos[index].position_ms != position_ms {
                self.videos[index].position_ms = position_ms;
                self.dirty = true;
            }
            return;
        }
        if self.videos.len() == MAX_POSITIONS {
            self.videos.remove(0);
        }
        self.videos.push(StoredPosition {
            path: path.to_path_buf(),
            position_ms,
        });
        self.dirty = true;
    }

    pub fn flush(&mut self) -> Result<()> {
        if !self.dirty {
            return Ok(());
        }
        let Some(path) = self.path.as_ref() else {
            return Ok(());
        };
        let parent = path
            .parent()
            .ok_or_else(|| MediaError::new("video position store has no parent folder"))?;
        std::fs::create_dir_all(parent)?;
        let bytes = serde_json::to_vec_pretty(&DiskPositions {
            version: STORE_VERSION,
            videos: self.videos.clone(),
        })?;
        let temporary = path.with_extension(format!("json.{}.tmp", std::process::id()));
        let result = (|| -> Result<()> {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)?;
            file.write_all(&bytes)?;
            file.sync_all()?;
            drop(file);
            std::fs::rename(&temporary, path)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
        result?;
        self.dirty = false;
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.videos.len()
    }

    pub fn is_empty(&self) -> bool {
        self.videos.is_empty()
    }
}
