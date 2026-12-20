//! Run discovery and state operations on a worker, outside the APP lock.
use std::{
    ffi::OsString,
    fs,
    io::{self, Write},
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr,
    sync::atomic::{AtomicUsize, Ordering},
};

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
const fn guid(id: u128) -> Guid {
    Guid(
        (id >> 96) as u32,
        (id >> 80) as u16,
        (id >> 64) as u16,
        (id as u64).to_be_bytes(),
    )
}
const DESKTOP: Guid = guid(0xB4BFCC3A_DB2C_424C_B029_7FE99A87C641);
const DOWNLOADS: Guid = guid(0x374DE290_123F_4565_9164_39C4925E467B);
const DOCUMENTS: Guid = guid(0xFDD39AD0_238F_46AF_ADB4_6C85480369C7);
const PICTURES: Guid = guid(0x33E28130_4E1E_4676_835A_98395C3BC3BB);
const MUSIC: Guid = guid(0x4BD8D571_6D19_48D3_BE97_422220080E43);
#[link(name = "shell32")]
extern "system" {
    fn SHGetKnownFolderPath(id: *const Guid, flags: u32, token: isize, out: *mut *mut u16) -> i32;
}
#[link(name = "ole32")]
extern "system" {
    fn CoTaskMemFree(p: *mut std::ffi::c_void);
}
#[link(name = "kernel32")]
extern "system" {
    fn GetLogicalDrives() -> u32;
    fn GetDriveTypeW(root: *const u16) -> u32;
    fn GetDiskFreeSpaceExW(
        root: *const u16,
        available: *mut u64,
        total: *mut u64,
        free: *mut u64,
    ) -> i32;
}
fn known(id: &Guid) -> Option<PathBuf> {
    unsafe {
        let mut p = ptr::null_mut();
        let hr = SHGetKnownFolderPath(id, 0, 0, &mut p);
        // Shell owns the allocation contract even on failure.
        let path = (hr >= 0 && !p.is_null()).then(|| {
            let mut n = 0;
            while *p.add(n) != 0 {
                n += 1;
            }
            PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(p, n)))
        });
        CoTaskMemFree(p.cast());
        path
    }
}

#[derive(Debug, Clone)]
pub struct QuickAccess {
    pub label: &'static str,
    pub path: PathBuf,
    pub color_index: usize,
}
pub fn quick_access(pins: &PinConfig) -> Vec<QuickAccess> {
    let docs = known(&DOCUMENTS);
    let projects = docs.as_ref().map(|d| d.join("Projects"));
    let folders = [
        ("Desktop", known(&DESKTOP)),
        ("Downloads", known(&DOWNLOADS)),
        ("Documents", docs),
        ("Pictures", known(&PICTURES)),
        ("Projects", projects),
        ("Music", known(&MUSIC)),
    ];
    let mut cards = vec![];
    for (i, (label, path)) in folders.into_iter().enumerate() {
        if pins.enabled[i] {
            if let Some(path) = path {
                add_card(&mut cards, label, path, i);
            }
        }
    }
    for (i, path) in pins.extra.iter().enumerate() {
        add_card(&mut cards, "Pinned", path.clone(), i % 6);
    }
    cards
}
fn add_card(cards: &mut Vec<QuickAccess>, label: &'static str, path: PathBuf, color_index: usize) {
    if path.is_dir() && !cards.iter().any(|c| c.path == path) {
        cards.push(QuickAccess {
            label,
            path,
            color_index,
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveKind {
    Fixed,
    Removable,
    Network,
    Other,
}
#[derive(Debug, Clone)]
pub struct DriveUsage {
    pub letter: char,
    pub label: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub kind: DriveKind,
}
pub fn drives() -> Vec<DriveUsage> {
    let mask = unsafe { GetLogicalDrives() };
    let mut result = vec![];
    for i in 0..26 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i) as char;
        let root = [letter as u16, 58, 92, 0];
        let (kind, name) = match unsafe { GetDriveTypeW(root.as_ptr()) } {
            2 => (DriveKind::Removable, "Removable Disk"),
            3 => (DriveKind::Fixed, "Local Disk"),
            4 => (DriveKind::Network, "Network Drive"),
            _ => (DriveKind::Other, "Drive"),
        };
        let (mut total_bytes, mut free_bytes) = (0, 0);
        if unsafe {
            GetDiskFreeSpaceExW(
                root.as_ptr(),
                &mut free_bytes,
                &mut total_bytes,
                ptr::null_mut(),
            )
        } != 0
        {
            result.push(DriveUsage {
                letter,
                label: format!("{name} ({letter}:)"),
                total_bytes,
                free_bytes,
                kind,
            });
        }
    }
    result
}

fn save(dir: &Path, name: &str, data: &str) -> io::Result<()> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(
        "{name}.{}.{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    let written = file
        .write_all(data.as_bytes())
        .and_then(|_| file.sync_all());
    drop(file);
    let result = written.and_then(|_| fs::rename(&tmp, dir.join(name)));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
fn save_paths(dir: &Path, name: &str, mut data: String, paths: &[PathBuf]) -> io::Result<()> {
    for path in paths {
        let s = path
            .to_str()
            .filter(|s| !s.contains(['\r', '\n', '\0']))
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Invalid path"))?;
        data.push('\n');
        data.push_str(s);
    }
    save(dir, name, &data)
}
const PINS: &str = "home-pins.txt";
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinConfig {
    pub enabled: [bool; 6],
    pub extra: Vec<PathBuf>,
}
impl Default for PinConfig {
    fn default() -> Self {
        Self {
            enabled: [true; 6],
            extra: vec![],
        }
    }
}
impl PinConfig {
    pub fn load(dir: &Path) -> Self {
        let Ok(data) = fs::read_to_string(dir.join(PINS)) else {
            return Self::default();
        };
        let mut lines = data.lines();
        let flags = lines.next().unwrap_or_default().as_bytes();
        if flags.len() != 6 || !flags.iter().all(|b| matches!(b, b'0' | b'1')) {
            return Self::default();
        }
        Self {
            enabled: std::array::from_fn(|i| flags[i] == b'1'),
            extra: lines
                .map(PathBuf::from)
                .filter(|p| p.is_absolute() && p.is_dir())
                .collect(),
        }
    }
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        save_paths(
            dir,
            PINS,
            self.enabled
                .map(|b| if b { '1' } else { '0' })
                .iter()
                .collect(),
            &self.extra,
        )
    }
}

const HISTORY: &str = "home-recent.txt";
const OPT_IN: &str = "home-recent-enabled.txt";
pub struct RecentFiles {
    dir: PathBuf,
    enabled: bool,
    paths: Vec<PathBuf>,
}
impl RecentFiles {
    pub fn saved_enabled(dir: &Path) -> bool {
        fs::read(dir.join(OPT_IN)).is_ok_and(|v| v == b"1")
    }
    pub fn load(dir: &Path, enabled: bool) -> Self {
        let mut paths = vec![];
        if enabled {
            if let Ok(data) = fs::read_to_string(dir.join(HISTORY)) {
                let mut lines = data.lines();
                if lines.next() == Some("recent-v1") {
                    for path in lines
                        .map(PathBuf::from)
                        .filter(|p| p.is_absolute() && p.is_file())
                    {
                        if !paths.contains(&path) {
                            paths.push(path);
                        }
                        if paths.len() == 12 {
                            break;
                        }
                    }
                }
            }
        }
        Self {
            dir: dir.into(),
            enabled,
            paths,
        }
    }
    pub fn set_enabled(&mut self, dir: &Path, on: bool) -> io::Result<()> {
        save(dir, OPT_IN, if on { "1" } else { "0" })?;
        *self = Self::load(dir, on);
        Ok(())
    }
    pub fn record(&mut self, path: &Path) {
        if !self.enabled || !path.is_file() {
            return;
        }
        let Ok(path) = std::path::absolute(path) else {
            return;
        };
        self.paths.retain(|p| p != &path && p.is_file());
        self.paths.insert(0, path);
        self.paths.truncate(12);
        // Recording is best effort. Keep session history if storage is unavailable.
        let _ = save_paths(&self.dir, HISTORY, "recent-v1".into(), &self.paths);
    }
    pub fn items(&self) -> Vec<PathBuf> {
        self.paths.iter().filter(|p| p.is_file()).cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "home-{}-{name}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&d).unwrap();
        d
    }
    #[test]
    fn discovery() {
        let cards = quick_access(&PinConfig::default());
        println!("cards {cards:?}");
        let mut seen = std::collections::HashSet::new();
        for c in cards {
            assert!(c.path.is_dir() && seen.insert(c.path) && c.color_index < 6);
        }
        let list = drives();
        println!("drives {list:?}");
        assert!(list
            .iter()
            .all(|d| d.letter.is_ascii_uppercase() && d.total_bytes >= d.free_bytes));
        assert!(list
            .iter()
            .any(|d| d.kind == DriveKind::Fixed && d.total_bytes > d.free_bytes));
    }
    #[test]
    fn pins() {
        let d = fixture("pins");
        let missing = d.join("Projects");
        let mut cards = vec![];
        add_card(&mut cards, "Projects", missing.clone(), 4);
        assert!(cards.is_empty());
        let mut pins = PinConfig {
            enabled: [false; 6],
            extra: vec![d.clone(), missing],
        };
        pins.save(&d).unwrap();
        pins.extra.pop();
        assert_eq!(PinConfig::load(&d), pins);
        assert_eq!(quick_access(&pins)[0].path, d);
        fs::write(d.join(PINS), "broken").unwrap();
        assert_eq!(PinConfig::load(&d), PinConfig::default());
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn recent() {
        let d = fixture("recent");
        let mut r = RecentFiles::load(&d, RecentFiles::saved_enabled(&d));
        let files: Vec<_> = (0..14).map(|i| d.join(i.to_string())).collect();
        for f in &files {
            fs::write(f, "").unwrap();
            r.record(f);
        }
        assert!(r.items().is_empty() && !d.join(HISTORY).exists());
        r.set_enabled(&d, true).unwrap();
        for f in &files {
            r.record(f);
        }
        assert_eq!(
            r.items(),
            files[2..].iter().rev().cloned().collect::<Vec<_>>()
        );
        r.record(&files[3]);
        assert_eq!(r.items()[0], files[3]);
        assert_eq!(r.items()[1], files[13]);
        fs::remove_file(&files[13]).unwrap();
        assert_eq!(r.items().len(), 11);
        assert_eq!(
            RecentFiles::load(&d, RecentFiles::saved_enabled(&d)).items(),
            r.items()
        );
        r.set_enabled(&d, false).unwrap();
        assert!(!RecentFiles::saved_enabled(&d) && r.items().is_empty());
        fs::write(d.join(HISTORY), "broken").unwrap();
        assert!(RecentFiles::load(&d, true).items().is_empty());
        fs::remove_dir_all(d).unwrap();
    }
}
