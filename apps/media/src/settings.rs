use crate::subtitles::SubtitleSettings;
use crate::{MediaError, Result};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

const STORE_VERSION: u32 = 1;
const MAX_SETTINGS_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaSettings {
    version: u32,
    volume: f64,
    rate: f64,
    subtitles: SubtitleSettings,
    #[serde(skip)]
    path: Option<PathBuf>,
    #[serde(skip)]
    dirty: bool,
}

impl Default for MediaSettings {
    fn default() -> Self {
        Self {
            version: STORE_VERSION,
            volume: 1.0,
            rate: 1.0,
            subtitles: SubtitleSettings::default(),
            path: None,
            dirty: false,
        }
    }
}

impl MediaSettings {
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
        if metadata.len() > MAX_SETTINGS_BYTES {
            return Err(MediaError::new("media settings exceed 64 KiB"));
        }
        let bytes = std::fs::read(&path)?;
        let mut settings: Self = serde_json::from_slice(&bytes)?;
        settings.validate()?;
        settings.path = Some(path);
        settings.dirty = false;
        Ok(settings)
    }

    pub fn load_default() -> (Self, Option<String>) {
        let Some(base) = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("APPDATA"))
        else {
            return (
                Self::default(),
                Some(
                    "playback settings are not being saved: no per-user folder is available"
                        .to_string(),
                ),
            );
        };
        let path = PathBuf::from(base)
            .join("LyfeOS")
            .join("Media")
            .join("settings.json");
        Self::load_or_set_aside(path)
    }

    /// Starts afresh when the file is damaged and keeps the old one beside it.
    pub fn load_or_set_aside(path: PathBuf) -> (Self, Option<String>) {
        let error = match Self::load(path.clone()) {
            Ok(settings) => return (settings, None),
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
                    "playback settings were damaged and start afresh; the old file is {}",
                    aside.display()
                )),
            );
        }
        (
            Self::default(),
            Some(format!("playback settings are not being saved: {error}")),
        )
    }

    pub fn validate(&self) -> Result<()> {
        if self.version != STORE_VERSION {
            return Err(MediaError::new("unsupported media settings version"));
        }
        if !self.volume.is_finite() || !(0.0..=1.0).contains(&self.volume) {
            return Err(MediaError::new("saved volume is outside 0%–100%"));
        }
        if !self.rate.is_finite() || !(0.5..=2.0).contains(&self.rate) {
            return Err(MediaError::new("saved speed is outside 0.5x–2x"));
        }
        self.subtitles.validate()?;
        Ok(())
    }

    pub fn volume(&self) -> f64 {
        self.volume
    }

    pub fn set_volume(&mut self, volume: f64) {
        let volume = volume.clamp(0.0, 1.0);
        if self.volume != volume {
            self.volume = volume;
            self.dirty = true;
        }
    }

    pub fn rate(&self) -> f64 {
        self.rate
    }

    pub fn set_rate(&mut self, rate: f64) {
        let rate = rate.clamp(0.5, 2.0);
        if self.rate != rate {
            self.rate = rate;
            self.dirty = true;
        }
    }

    pub fn subtitles(&self) -> SubtitleSettings {
        self.subtitles
    }

    pub fn set_subtitles(&mut self, subtitles: SubtitleSettings) -> Result<()> {
        let subtitles = subtitles.validate()?;
        if self.subtitles != subtitles {
            self.subtitles = subtitles;
            self.dirty = true;
        }
        Ok(())
    }

    pub fn flush(&mut self) -> Result<()> {
        if !self.dirty {
            return Ok(());
        }
        let Some(path) = self.path.as_ref() else {
            return Ok(());
        };
        self.validate()?;
        let parent = path
            .parent()
            .ok_or_else(|| MediaError::new("media settings have no parent folder"))?;
        std::fs::create_dir_all(parent)?;
        let bytes = serde_json::to_vec_pretty(self)?;
        let temporary = temporary_path(path);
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

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }
}

fn temporary_path(path: &Path) -> PathBuf {
    path.with_extension(format!("json.{}.tmp", std::process::id()))
}
