//! Bounded, asynchronous icon cache.
//!
//! The UI thread never touches the shell: it asks for a key, the single icon
//! worker extracts it (STA COM on that thread) and posts the handle back.
//! The cache is a strict LRU capped at [`MAX_ICONS`], pending work is capped at
//! [`MAX_PENDING`], and failures are remembered as a null icon so a missing
//! file type cannot cause an endless retry loop.
//!
//! Memory bound: 256 icons at 32x32 (4 bytes/px) is roughly 1 MiB plus handles,
//! independent of how many files a query returns.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc;

use search_core::model::{Action, SearchHit, Source};

use super::icons::{extract, IconKey};
use super::win32::*;

pub const MAX_ICONS: usize = 256;
pub const MAX_PENDING: usize = 64;

struct IconRequest {
    key: IconKey,
}

/// Owned by the UI thread when an extracted icon arrives.
pub struct IconReady {
    pub cache_key: String,
    pub icon: HICON,
}

pub struct IconCache {
    hwnd: HWND,
    entries: HashMap<String, HICON>,
    order: VecDeque<String>,
    pending: HashSet<String>,
    sender: Option<mpsc::Sender<IconRequest>>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl IconCache {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            entries: HashMap::new(),
            order: VecDeque::new(),
            pending: HashSet::new(),
            sender: None,
            worker: None,
        }
    }

    /// Start the extraction thread on first use. A hidden, idle launcher pays
    /// nothing for icons it never requested.
    fn ensure_worker(&mut self) {
        if self.sender.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::channel::<IconRequest>();
        let hwnd = self.hwnd;
        let worker = std::thread::Builder::new()
            .name("search-icons".into())
            .spawn(move || {
                unsafe {
                    let _ = CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED);
                }
                while let Ok(request) = receiver.recv() {
                    let icon = extract(&request.key);
                    let ready = Box::new(IconReady {
                        cache_key: request.key.cache_key(),
                        icon,
                    });
                    let pointer = Box::into_raw(ready);
                    let posted = unsafe { PostMessageW(hwnd, WM_APP_ICON, 0, pointer as isize) } != 0;
                    if !posted {
                        unsafe { drop(Box::from_raw(pointer)) };
                    }
                }
                unsafe { CoUninitialize() };
            })
            .ok();
        if worker.is_some() {
            self.sender = Some(sender);
            self.worker = worker;
        }
    }

    #[allow(dead_code)] // diagnostics surface used by tests and future views
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    #[allow(dead_code)]
    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    /// Cached icon for a hit, or 0. Never blocks.
    pub fn get_for_hit(&self, hit: &SearchHit) -> HICON {
        match key_for_hit(hit) {
            Some(key) => self.entries.get(&key.cache_key()).copied().unwrap_or(0),
            None => 0,
        }
    }

    /// Queue icons for a result list, in display order. Requests beyond the
    /// pending cap are dropped (the fallback glyph stays visible).
    pub fn request_hits(&mut self, hits: &[SearchHit]) {
        for hit in hits {
            let Some(key) = key_for_hit(hit) else {
                continue;
            };
            self.request(key);
        }
    }

    pub fn request(&mut self, key: IconKey) {
        let cache_key = key.cache_key();
        if self.entries.contains_key(&cache_key) || self.pending.contains(&cache_key) {
            return;
        }
        if self.pending.len() >= MAX_PENDING {
            return;
        }
        self.ensure_worker();
        let Some(sender) = &self.sender else {
            return;
        };
        if sender.send(IconRequest { key }).is_ok() {
            self.pending.insert(cache_key);
        }
    }

    /// Called on the UI thread when the worker posts an icon.
    pub fn accept(&mut self, ready: IconReady) {
        self.pending.remove(&ready.cache_key);
        if self.entries.contains_key(&ready.cache_key) {
            if ready.icon != 0 {
                unsafe { DestroyIcon(ready.icon) };
            }
            return;
        }
        while self.entries.len() >= MAX_ICONS {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some(icon) = self.entries.remove(&oldest) {
                if icon != 0 {
                    unsafe { DestroyIcon(icon) };
                }
            }
        }
        self.entries.insert(ready.cache_key.clone(), ready.icon);
        self.order.push_back(ready.cache_key);
    }

    /// True while the worker still has a live channel.
    #[allow(dead_code)]
    pub fn is_running(&self) -> bool {
        self.sender.is_some()
    }
}

impl Drop for IconCache {
    fn drop(&mut self) {
        self.sender = None;
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        unsafe {
            for (_, icon) in self.entries.drain() {
                if icon != 0 {
                    DestroyIcon(icon);
                }
            }
        }
        self.order.clear();
    }
}

/// Settings pages use the real Settings app icon when it exists.
fn settings_icon() -> Option<PathBuf> {
    let path = PathBuf::from(r"C:\Windows\ImmersiveControlPanel\SystemSettings.exe");
    path.exists().then_some(path)
}

/// The icon key for a result. Apps and settings are per-path, files are
/// per-extension, folders share one icon.
fn key_for_hit(hit: &SearchHit) -> Option<IconKey> {
    match hit.source() {
        Source::App => hit
            .item
            .path
            .clone()
            .or_else(|| match &hit.item.action {
                Action::OpenPath(path) => Some(path.clone()),
                Action::OpenUri(_) => None,
            })
            .map(IconKey::Path),
        Source::Setting => settings_icon().map(IconKey::Path),
        Source::Folder => Some(IconKey::Folder),
        Source::File => Some(
            hit.item
                .path
                .as_ref()
                .map(|path| IconKey::for_file(path, false))
                .unwrap_or(IconKey::File),
        ),
    }
}
