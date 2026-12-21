use crate::{MediaError, Result};
#[cfg(windows)]
use std::path::{Component, Prefix};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Image,
    Audio,
    Video,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaItem {
    path: PathBuf,
    kind: MediaKind,
}

impl MediaItem {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn kind(&self) -> MediaKind {
        self.kind
    }

    pub fn name(&self) -> String {
        self.path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.path.display().to_string())
    }
}

#[derive(Debug, Clone)]
pub struct MediaLibrary {
    items: Vec<MediaItem>,
    current: usize,
}

fn canonical_local_path(path: &Path) -> Result<PathBuf> {
    #[cfg(windows)]
    reject_non_local_prefix(path)?;
    let path = std::fs::canonicalize(path)
        .map_err(|error| MediaError::new(format!("cannot open {}: {error}", path.display())))?;
    #[cfg(windows)]
    reject_non_local_prefix(&path)?;
    Ok(path)
}

#[cfg(windows)]
fn reject_non_local_prefix(path: &Path) -> Result<()> {
    if let Some(Component::Prefix(prefix)) = path.components().next() {
        if matches!(
            prefix.kind(),
            Prefix::UNC(..) | Prefix::VerbatimUNC(..) | Prefix::DeviceNS(..)
        ) {
            return Err(MediaError::new(format!(
                "{} is not a local disk path",
                path.display()
            )));
        }
    }
    Ok(())
}

impl MediaLibrary {
    pub fn open(path: &Path) -> Result<Self> {
        let path = canonical_local_path(path)?;
        let metadata = std::fs::metadata(&path)
            .map_err(|error| MediaError::new(format!("cannot open {}: {error}", path.display())))?;
        let (folder, selected) = if metadata.is_dir() {
            (path, None)
        } else if metadata.is_file() {
            let selected = MediaItem::from_path(&path)?;
            (
                path.parent()
                    .ok_or_else(|| {
                        MediaError::new(format!("{} has no parent folder", path.display()))
                    })?
                    .to_path_buf(),
                Some(selected),
            )
        } else {
            return Err(MediaError::new(format!(
                "{} is not a regular file or folder",
                path.display()
            )));
        };
        let selected_path = selected
            .as_ref()
            .map(MediaItem::path)
            .map(Path::to_path_buf);
        let selected_kind = selected.as_ref().map(MediaItem::kind);
        let mut items = Vec::new();
        for entry in std::fs::read_dir(&folder).map_err(|error| {
            MediaError::new(format!("cannot read {}: {error}", folder.display()))
        })? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            if let Ok(item) = MediaItem::from_path(&entry.path()) {
                items.push(item);
            }
        }
        items.sort_by(|left, right| {
            left.name()
                .to_lowercase()
                .cmp(&right.name().to_lowercase())
                .then_with(|| left.path.cmp(&right.path))
        });
        if items.is_empty() {
            return Err(MediaError::new(format!(
                "no supported media found in {}",
                folder.display()
            )));
        }
        let current = selected_path
            .as_ref()
            .and_then(|path| items.iter().position(|item| item.path() == path))
            .or_else(|| {
                selected_kind.and_then(|kind| items.iter().position(|item| item.kind() == kind))
            })
            .unwrap_or(0);
        Ok(Self { items, current })
    }

    pub fn items(&self) -> &[MediaItem] {
        &self.items
    }

    pub fn current_index(&self) -> usize {
        self.current
    }

    pub fn current(&self) -> &MediaItem {
        &self.items[self.current]
    }

    pub fn candidate(&self, delta: i32) -> Option<usize> {
        if delta == 0 {
            return Some(self.current);
        }
        let kind = self.current().kind();
        let mut index = self.current;
        for _ in 0..self.items.len() {
            index = if delta.is_positive() {
                (index + 1) % self.items.len()
            } else {
                (index + self.items.len() - 1) % self.items.len()
            };
            if self.items[index].kind() == kind {
                return Some(index);
            }
        }
        None
    }

    fn set_current(&mut self, index: usize) {
        self.current = index;
    }
}

impl MediaItem {
    fn from_path(path: &Path) -> Result<Self> {
        let extension = path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let kind = match extension.as_str() {
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" => MediaKind::Image,
            "mp3" | "wav" | "m4a" | "aac" | "wma" | "flac" | "ogg" | "opus" => MediaKind::Audio,
            "mp4" | "m4v" | "mov" | "wmv" | "avi" | "mkv" | "webm" | "mpeg" | "mpg" => {
                MediaKind::Video
            }
            _ => {
                return Err(MediaError::new(format!(
                    "unsupported media extension: {}",
                    path.display()
                )))
            }
        };
        Ok(Self {
            path: path.to_path_buf(),
            kind,
        })
    }
}

pub(crate) fn set_library_current(library: &mut MediaLibrary, index: usize) {
    library.set_current(index);
}
