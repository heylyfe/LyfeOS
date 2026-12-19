//! Native Windows shell icon extraction for launcher results.
//!
//! Icons are extracted on demand by a worker thread (never the UI thread),
//! owned by the caller and destroyed with `DestroyIcon`. The caller caches
//! them with a bounded LRU. `extract` must run on a thread with COM
//! initialized as an STA (`CoInitializeEx(.., COINIT_APARTMENTTHREADED)`).

use std::path::{Path, PathBuf};

use super::win32::HICON;

/// What an icon is needed for. Keys are deliberately coarse so the cache stays
/// small: every PDF shares one icon, every folder one icon, apps are per-path.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum IconKey {
    /// A real shell object: shortcut, executable, settings app.
    Path(PathBuf),
    /// A file type by extension (no leading dot required).
    Extension(String),
    /// The standard folder icon.
    Folder,
    /// The generic unknown-file icon.
    File,
}

impl IconKey {
    pub fn cache_key(&self) -> String {
        match self {
            IconKey::Path(path) => {
                format!("p:{}", path.to_string_lossy().to_ascii_lowercase())
            }
            IconKey::Extension(ext) => {
                format!("e:{}", ext.trim_start_matches('.').to_ascii_lowercase())
            }
            IconKey::Folder => "d:folder".to_string(),
            IconKey::File => "f:generic".to_string(),
        }
    }

    /// Coarse key for an existing file: extension-based, folder for dirs.
    pub fn for_file(path: &Path, is_dir: bool) -> Self {
        if is_dir {
            return IconKey::Folder;
        }
        match path.extension().map(|e| e.to_string_lossy().to_string()) {
            Some(ext) if !ext.is_empty() => IconKey::Extension(ext),
            _ => IconKey::File,
        }
    }
}

/// Extract a 32x32 shell icon. Returns 0 on failure. The caller owns the
/// handle and must call `DestroyIcon` when evicting it from the cache.
pub fn extract(key: &IconKey) -> HICON {
    let _ = key;
    todo!("Worker A implements shell icon extraction with SHGetFileInfoW")
}
