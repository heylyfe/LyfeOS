//! Native Windows shell icon extraction for launcher results.
//!
//! Icons are extracted on demand by a worker thread (never the UI thread),
//! owned by the caller and destroyed with `DestroyIcon`. The caller caches
//! them with a bounded LRU. `extract` must run on a thread with COM
//! initialized as an STA (`CoInitializeEx(.., COINIT_APARTMENTTHREADED)`).

use std::path::{Path, PathBuf};

use super::win32::{
    shell_image_icon, wide, ExtractIconExW, HICON, SHFILEINFOW, SHGetFileInfoW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL,
    SHGFI_ICON, SHGFI_LARGEICON, SHGFI_SHELLICONSIZE, SHGFI_USEFILEATTRIBUTES,
};

/// What an icon is needed for. Keys are deliberately coarse so the cache stays
/// small: every PDF shares one icon, every folder one icon, apps are per-path.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum IconKey {
    /// A real shell object: shortcut, executable, settings app.
    Path(PathBuf),
    /// A program found on `PATH`: only its own icon is worth showing.
    Command(PathBuf),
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
            IconKey::Command(path) => {
                format!("c:{}", path.to_string_lossy().to_ascii_lowercase())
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

/// Call SHGetFileInfoW with the given path, attributes and flags.
/// Returns the HICON from the SHFILEINFOW (0 on failure).
fn shget_icon(path: &str, attrs: u32, flags: u32) -> HICON {
    let wide_path = wide(path);
    let mut info = SHFILEINFOW::default();
    let result = unsafe {
        SHGetFileInfoW(
            wide_path.as_ptr(),
            attrs,
            &mut info,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            flags,
        )
    };
    if result == 0 {
        0
    } else {
        info.hIcon
    }
}

/// Extract an icon `size` pixels square. Apps and programs come from the
/// shell's image factory, which is sharp at any scaling; file types, folders
/// and any factory failure use `SHGetFileInfoW`. Returns 0 on failure, and for
/// a command with no icon of its own. The caller owns the handle and must call
/// `DestroyIcon` when evicting it from the cache.
pub fn extract(key: &IconKey, size: i32) -> HICON {
    let base_flags = SHGFI_ICON | SHGFI_LARGEICON | SHGFI_SHELLICONSIZE;

    match key {
        IconKey::Command(path) => {
            // Without icon resources the shell hands out the same generic
            // window for every tool; the caller draws a command glyph instead.
            let own = unsafe {
                ExtractIconExW(
                    wide(&path.to_string_lossy()).as_ptr(),
                    -1,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                )
            };
            if own == 0 {
                0
            } else {
                extract(&IconKey::Path(path.clone()), size)
            }
        }
        IconKey::Path(path) => {
            let sharp = shell_image_icon(path, size);
            if sharp != 0 {
                return sharp;
            }
            let path_str = path.to_string_lossy();
            // First try the real path (so .lnk shortcuts resolve to their target icon).
            let h = shget_icon(&path_str, 0, base_flags);
            if h != 0 {
                return h;
            }
            // Fallback: treat as a file or directory based on the path.
            let is_dir = path.is_dir();
            let attrs = if is_dir {
                FILE_ATTRIBUTE_DIRECTORY
            } else {
                FILE_ATTRIBUTE_NORMAL
            };
            shget_icon(&path_str, attrs, base_flags | SHGFI_USEFILEATTRIBUTES)
        }
        IconKey::Extension(ext) => {
            let ext = ext.trim_start_matches('.');
            let fake_path = format!("x.{ext}");
            shget_icon(
                &fake_path,
                FILE_ATTRIBUTE_NORMAL,
                base_flags | SHGFI_USEFILEATTRIBUTES,
            )
        }
        IconKey::Folder => shget_icon(
            "folder",
            FILE_ATTRIBUTE_DIRECTORY,
            base_flags | SHGFI_USEFILEATTRIBUTES,
        ),
        IconKey::File => shget_icon(
            "x.unknown",
            FILE_ATTRIBUTE_NORMAL,
            base_flags | SHGFI_USEFILEATTRIBUTES,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::sync::Mutex;
    use super::super::win32::{CoInitializeEx, DestroyIcon, COINIT_APARTMENTTHREADED};

    /// SHGetFileInfoW and COM apartment state are process-global; parallel
    /// test threads interfere with each other. Serialize icon extraction.
    static ICO_LOCK: Mutex<()> = Mutex::new(());

    /// Initialize COM as STA on the test thread. Tolerates RPC_E_CHANGED_MODE
    /// (0x80010106) which occurs when the test harness already initialized COM
    /// as MTA on this thread.
    fn init_com() {
        unsafe {
            let hr = CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED);
            // S_OK = 0, S_FALSE = 1, RPC_E_CHANGED_MODE = 0x80010106u32 as i32
            assert!(
                hr == 0 || hr == 1 || hr == 0x80010106u32 as i32,
                "CoInitializeEx failed: hr={:#x}",
                hr
            );
        }
    }

    #[test]
    fn extract_explorer_exe() {
        let _guard = ICO_LOCK.lock().unwrap();
        init_com();
        let key = IconKey::Path(PathBuf::from(r"C:\Windows\explorer.exe"));
        let h = extract(&key, 32);
        assert_ne!(h, 0, "explorer.exe should yield an icon");
        unsafe { DestroyIcon(h) };
    }

    #[test]
    fn extract_extension_pdf() {
        let _guard = ICO_LOCK.lock().unwrap();
        init_com();
        let key = IconKey::Extension("pdf".to_string());
        let h = extract(&key, 32);
        assert_ne!(h, 0, "pdf extension should yield an icon");
        unsafe { DestroyIcon(h) };
    }

    #[test]
    fn extract_folder() {
        let _guard = ICO_LOCK.lock().unwrap();
        init_com();
        let h = extract(&IconKey::Folder, 32);
        assert_ne!(h, 0, "folder should yield an icon");
        unsafe { DestroyIcon(h) };
    }

    #[test]
    fn extract_file() {
        let _guard = ICO_LOCK.lock().unwrap();
        init_com();
        let h = extract(&IconKey::File, 32);
        assert_ne!(h, 0, "generic file should yield an icon");
        unsafe { DestroyIcon(h) };
    }

    #[test]
    fn extract_shortcut_lnk() {
        let _guard = ICO_LOCK.lock().unwrap();
        init_com();
        let lnk_path = r"C:\Users\Nathan\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\T3 Code (Nightly).lnk";
        if !Path::new(lnk_path).exists() {
            eprintln!("skip: {lnk_path} does not exist");
            return;
        }
        let key = IconKey::Path(PathBuf::from(lnk_path));
        let h = extract(&key, 32);
        assert_ne!(h, 0, "shortcut should yield an icon");
        unsafe { DestroyIcon(h) };
    }

    #[test]
    fn cache_key_case_insensitive() {
        let a = IconKey::Path(PathBuf::from(r"C:\Windows\Explorer.exe"));
        let b = IconKey::Path(PathBuf::from(r"c:\windows\explorer.EXE"));
        assert_eq!(a.cache_key(), b.cache_key(), "path cache keys must be case-insensitive");

        let c = IconKey::Extension("PDF".to_string());
        let d = IconKey::Extension("pdf".to_string());
        assert_eq!(c.cache_key(), d.cache_key(), "extension cache keys must be case-insensitive");

        let e = IconKey::Extension(".pdf".to_string());
        assert_eq!(c.cache_key(), e.cache_key(), "leading dot should be stripped");
    }

    #[test]
    fn cache_key_distinct_per_kind() {
        let keys = [
            IconKey::Path(PathBuf::from("x")).cache_key(),
            IconKey::Extension("pdf".to_string()).cache_key(),
            IconKey::Folder.cache_key(),
            IconKey::File.cache_key(),
        ];
        for i in 0..keys.len() {
            for j in (i + 1)..keys.len() {
                assert_ne!(keys[i], keys[j], "keys {i} and {j} must differ");
            }
        }
    }

    #[test]
    fn for_file_maps_correctly() {
        // Directory -> Folder
        let dir = IconKey::for_file(Path::new(r"C:\Users\Nathan\Documents"), true);
        assert_eq!(dir, IconKey::Folder);

        // .pdf file -> Extension("pdf")
        let pdf = IconKey::for_file(Path::new(r"C:\docs\report.pdf"), false);
        assert_eq!(pdf, IconKey::Extension("pdf".to_string()));

        // No extension -> File
        let no_ext = IconKey::for_file(Path::new(r"C:\docs\README"), false);
        assert_eq!(no_ext, IconKey::File);

        // Uppercase extension preserved in the key (cache_key lowercases it)
        let upper = IconKey::for_file(Path::new(r"C:\docs\REPORT.PDF"), false);
        assert_eq!(upper, IconKey::Extension("PDF".to_string()));
        assert_eq!(
            upper.cache_key(),
            IconKey::Extension("pdf".to_string()).cache_key()
        );
    }
}

