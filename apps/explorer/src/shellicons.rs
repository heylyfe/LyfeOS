//! Poll from the UI thread. Serialize drawing with eviction and cache destruction.
use std::{
    collections::{HashMap, HashSet},
    ffi::c_void,
    os::windows::ffi::OsStrExt,
    path::Path,
    sync::{mpsc, Mutex},
};

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct IconKey {
    pub ext: String,
    pub is_dir: bool,
}

impl IconKey {
    pub fn new(ext: &str, is_dir: bool) -> Self {
        let ext = ext.trim_start_matches('.');
        let ext = if is_dir {
            String::new()
        } else if ext.is_empty()
            || ext.len() > 255
            || ext
                .chars()
                .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
        {
            "file".into()
        } else {
            ext.to_lowercase()
        };
        Self { ext, is_dir }
    }

    fn job(&self, large: bool) -> Job {
        (Self::new(&self.ext, self.is_dir), large)
    }
}

type Job = (IconKey, bool);
struct Icon(usize);

impl Drop for Icon {
    fn drop(&mut self) {
        // SHGFI_ICON transfers one owned HICON to us.
        unsafe {
            DestroyIcon(self.0);
        }
    }
}

struct State {
    ready: HashMap<Job, (Icon, std::time::Instant)>,
    pending: HashSet<Job>,
    results: mpsc::Receiver<(Job, Option<Icon>)>,
}

pub struct IconCache {
    jobs: mpsc::Sender<Job>,
    state: Mutex<State>,
}

impl IconCache {
    pub fn new() -> Self {
        let (jobs, queue) = mpsc::channel::<Job>();
        let (done, results) = mpsc::channel();
        std::thread::spawn(move || {
            // Fresh worker apartment for shell extensions. Balance successful COM initialization.
            if unsafe { CoInitializeEx(std::ptr::null_mut(), 2) } < 0 {
                return;
            }
            for job in queue {
                let icon = extract(&job.0, job.1);
                if done.send((job, icon)).is_err() {
                    break;
                }
            }
            unsafe { CoUninitialize() };
        });
        Self {
            jobs,
            state: Mutex::new(State {
                ready: HashMap::new(),
                pending: HashSet::new(),
                results,
            }),
        }
    }

    /// Borrowed until eviction or drop. Contention counts as a miss.
    pub fn get(&self, key: &IconKey, large: bool) -> Option<usize> {
        let mut state = self.state.try_lock().ok()?;
        let (icon, used) = state.ready.get_mut(&key.job(large))?;
        *used = std::time::Instant::now();
        Some(icon.0)
    }

    pub fn request(&self, key: &IconKey, large: bool) {
        let job = key.job(large);
        let mut state = self.state.lock().unwrap();
        if !state.ready.contains_key(&job) && state.pending.insert(job.clone()) {
            if let Err(error) = self.jobs.send(job) {
                state.pending.remove(&error.0);
            }
        }
    }

    /// Publish successful results. Failed lookups may be requested again.
    pub fn drain(&self) -> Vec<(IconKey, bool, usize)> {
        let mut state = self.state.lock().unwrap();
        let mut out = Vec::new();
        while let Ok((job, result)) = state.results.try_recv() {
            state.pending.remove(&job);
            if let Some(icon) = result {
                out.push((job.0.clone(), job.1, icon.0));
                state.ready.insert(job, (icon, std::time::Instant::now()));
            }
        }
        out
    }

    pub fn evict(&self, max_entries: usize) {
        let mut state = self.state.lock().unwrap();
        let count = state.ready.len().saturating_sub(max_entries);
        if count == 0 {
            return;
        }
        let mut ages: Vec<_> = state
            .ready
            .iter()
            .map(|(job, (_, time))| (*time, job.clone()))
            .collect();
        ages.sort_unstable_by_key(|entry| entry.0);
        let removed: Vec<_> = ages
            .into_iter()
            .take(count)
            .filter_map(|(_, job)| state.ready.remove(&job))
            .collect();
        drop(state);
        drop(removed);
    }
}

impl Drop for IconCache {
    fn drop(&mut self) {
        // Receiver drop also frees undrained icons and stops the worker on its next send.
        self.state
            .get_mut()
            .unwrap_or_else(|e| e.into_inner())
            .ready
            .clear();
    }
}

#[repr(C)]
struct FileInfo {
    icon: usize,
    index: i32,
    attributes: u32,
    display: [u16; 260],
    kind: [u16; 80],
}

#[link(name = "shell32")]
extern "system" {
    fn SHGetFileInfoW(
        path: *const u16,
        attributes: u32,
        info: *mut FileInfo,
        size: u32,
        flags: u32,
    ) -> usize;
}
#[link(name = "user32")]
extern "system" {
    fn DestroyIcon(icon: usize) -> i32;
}
#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, flags: u32) -> i32;
    fn CoUninitialize();
}

/// Windows' type names, one lookup per extension. No file is touched.
#[derive(Default)]
pub struct TypeNames(HashMap<String, String>);

impl TypeNames {
    pub fn name(&mut self, path: &Path, directory: bool) -> String {
        if directory {
            return "File folder".to_string();
        }
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        self.0
            .entry(ext.clone())
            .or_insert_with(|| {
                let probe = if ext.is_empty() {
                    "x".to_string()
                } else {
                    format!("x.{ext}")
                };
                let wide: Vec<u16> = probe.encode_utf16().chain([0]).collect();
                let mut info: FileInfo = unsafe { std::mem::zeroed() };
                // SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES
                let ok = unsafe {
                    SHGetFileInfoW(
                        wide.as_ptr(),
                        0x80,
                        &mut info,
                        std::mem::size_of::<FileInfo>() as u32,
                        0x410,
                    )
                };
                let n = info.kind.iter().position(|&c| c == 0).unwrap_or(0);
                if ok != 0 && n > 0 {
                    String::from_utf16_lossy(&info.kind[..n])
                } else if ext.is_empty() {
                    "File".to_string()
                } else {
                    format!("{} File", ext.to_uppercase())
                }
            })
            .clone()
    }
}

fn lookup(path: &Path, directory: bool, large: bool, synthetic: bool) -> Option<Icon> {
    let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let attributes = if directory { 0x10 } else { 0x80 };
    // SHGFI_ICON, SHGFI_SMALLICON (large is zero), SHGFI_USEFILEATTRIBUTES.
    let flags = 0x100 | u32::from(!large) | if synthetic { 0x10 } else { 0 };
    // FileInfo is entirely integer fields. Both buffers live through this synchronous call.
    let mut info: FileInfo = unsafe { std::mem::zeroed() };
    let ok = unsafe {
        SHGetFileInfoW(
            wide.as_ptr(),
            attributes,
            &mut info,
            std::mem::size_of::<FileInfo>() as u32,
            flags,
        )
    };
    (ok != 0 && info.icon != 0).then(|| Icon(info.icon))
}

fn extract(key: &IconKey, large: bool) -> Option<Icon> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let suffix = if key.is_dir || key.ext == "file" {
        String::new()
    } else {
        format!(".{}", key.ext)
    };
    // Unknown extensions normally resolve to the shell's generic document icon.
    lookup(Path::new(&format!("x{suffix}")), key.is_dir, large, true).or_else(|| {
        let path = std::env::temp_dir().join(format!(
            "explorer-icon-{}-{}{suffix}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        if key.is_dir {
            std::fs::create_dir(&path).ok()?;
        } else {
            std::fs::File::create_new(&path).ok()?;
        }
        let icon = lookup(&path, key.is_dir, large, false);
        let _ = if key.is_dir {
            std::fs::remove_dir(path)
        } else {
            std::fs::remove_file(path)
        };
        icon
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn shell_cache() {
        fn thread_safe<T: Send + Sync>() {}
        thread_safe::<IconCache>();
        let cache = IconCache::new();
        let txt = IconKey::new("txt", false);
        assert_eq!(IconKey::new("TXT", false), txt);
        assert_eq!(IconKey::new("", false).ext, "file");
        let jobs = [
            (txt.clone(), false),
            (txt.clone(), true),
            (IconKey::new("", true), false),
            (IconKey::new("zzzqqq", false), false),
        ];
        for (key, large) in &jobs {
            assert_eq!(cache.get(key, *large), None);
            cache.request(key, *large);
            cache.request(key, *large);
        }
        let start = Instant::now();
        let mut seen = HashSet::new();
        loop {
            for (key, large, handle) in cache.drain() {
                assert_ne!(handle, 0);
                assert_eq!(cache.get(&key, large), Some(handle));
                assert_eq!(cache.get(&key, large), Some(handle));
                assert!(seen.insert((key, large)));
            }
            if cache.state.lock().unwrap().pending.is_empty() {
                break;
            }
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(seen, HashSet::from(jobs));
        cache.evict(1);
        assert_eq!(cache.state.lock().unwrap().ready.len(), 1);
        drop(cache);
    }
}
