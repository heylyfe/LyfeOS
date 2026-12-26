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
use std::sync::{mpsc, Arc, atomic::{AtomicBool, Ordering}};

use search_core::model::{Action, SearchHit, Source};

use super::icon_tone::{self, Tone};
use super::icons::{extract, IconKey};
use super::present;
use super::win32::*;

pub const MAX_ICONS: usize = 128;
pub const MAX_PENDING: usize = 64;

struct IconRequest {
    key: IconKey,
    size: i32,
}

/// Owned by the UI thread when an extracted icon arrives.
pub struct IconReady {
    retired: Arc<AtomicBool>,
    pub cache_key: String,
    pub icon: HICON,
    pub tone: Tone,
}

/// A cached icon and the tone computed from its pixels.
#[derive(Clone, Copy, Debug)]
pub struct IconEntry {
    pub icon: HICON,
    pub tone: Tone,
}

pub struct IconCache {
    hwnd: HWND,
    /// Edge length in pixels of the icons to extract.
    size: i32,
    retired: Arc<AtomicBool>,
    entries: HashMap<String, IconEntry>,
    order: VecDeque<String>,
    pending: HashSet<String>,
    sender: Option<mpsc::Sender<IconRequest>>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl IconCache {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            size: 32,
            retired: Arc::new(AtomicBool::new(false)),
            entries: HashMap::new(),
            order: VecDeque::new(),
            pending: HashSet::new(),
            sender: None,
            worker: None,
        }
    }

    /// Set the pixel size; a change drops the cache so icons stay sharp.
    pub fn set_size(&mut self, size: i32) {
        if size != self.size {
            self.suspend();
            self.size = size;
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
        let retired = Arc::clone(&self.retired);
        let worker = std::thread::Builder::new()
            .name("search-icons".into())
            .spawn(move || {
                unsafe {
                    let _ = CoInitializeEx(std::ptr::null_mut(), COINIT_APARTMENTTHREADED);
                }
                while let Ok(request) = receiver.recv() {
                    if retired.load(Ordering::Acquire) { break; }
                    let icon = extract(&request.key, request.size);
                    if retired.load(Ordering::Acquire) {
                        if icon != 0 { unsafe { DestroyIcon(icon); } }
                        break;
                    }
                    let tone = tone_of(icon);
                    let ready = Box::new(IconReady {
                        retired: Arc::clone(&retired),
                        cache_key: request.key.cache_key(),
                        icon,
                        tone,
                    });
                    let pointer = Box::into_raw(ready);
                    let posted = unsafe { PostMessageW(hwnd, WM_APP_ICON, 0, pointer as isize) } != 0;
                    if !posted {
                        unsafe { drop(Box::from_raw(pointer)); if icon != 0 { DestroyIcon(icon); } }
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

    /// Cached icon for a hit, or None. Never blocks.
    pub fn get_for_hit(&self, hit: &SearchHit) -> Option<IconEntry> {
        let key = key_for_hit(hit)?;
        self.entries.get(&key.cache_key()).copied()
    }

    /// Tone of the cached icon for a hit (diagnostics/tests).
    pub fn tone_for_hit(&self, hit: &SearchHit) -> Option<Tone> {
        self.get_for_hit(hit).map(|entry| entry.tone)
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
        if sender.send(IconRequest { key, size: self.size }).is_ok() {
            self.pending.insert(cache_key);
        }
    }

    /// Called on the UI thread when the worker posts an icon.
    pub fn accept(&mut self, ready: IconReady) -> bool {
        if ready.retired.load(Ordering::Acquire) {
            if ready.icon != 0 { unsafe { DestroyIcon(ready.icon); } }
            return false;
        }
        self.pending.remove(&ready.cache_key);
        if self.entries.contains_key(&ready.cache_key) {
            if ready.icon != 0 {
                unsafe { DestroyIcon(ready.icon) };
            }
            return false;
        }
        while self.entries.len() >= MAX_ICONS {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some(entry) = self.entries.remove(&oldest) {
                if entry.icon != 0 {
                    unsafe { DestroyIcon(entry.icon) };
                }
            }
        }
        self.entries.insert(
            ready.cache_key.clone(),
            IconEntry {
                icon: ready.icon,
                tone: ready.tone,
            },
        );
        self.order.push_back(ready.cache_key);
        true
    }

    /// Stop queued shell work without waiting on a slow shell extension.
    /// Already-posted handles are discarded by accept after retirement.
    pub fn suspend(&mut self) {
        self.retired.store(true, Ordering::Release);
        self.sender = None;
        self.worker.take();
        let size = self.size;
        *self = Self::new(self.hwnd);
        self.size = size;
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
            for (_, entry) in self.entries.drain() {
                if entry.icon != 0 {
                    DestroyIcon(entry.icon);
                }
            }
        }
        self.order.clear();
    }
}

/// Classify an icon's tone by drawing it into a 32x32 DIB and inspecting the
/// pixels. Runs on the icon worker thread; failure is not fatal (Neutral).
fn tone_of(icon: HICON) -> Tone {
    if icon == 0 {
        return Tone::Neutral;
    }
    icon_pixels(icon)
        .map(|pixels| icon_tone::classify(&pixels))
        .unwrap_or(Tone::Neutral)
}

fn icon_pixels(icon: HICON) -> Option<Vec<u8>> {
    const SIZE: i32 = 32;
    unsafe {
        let screen = GetDC(0);
        if screen == 0 {
            return None;
        }
        let hdc = CreateCompatibleDC(screen);
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIZE,
            biHeight: -SIZE,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(screen, &bmi, 0, &mut bits, 0, 0);
        let mut result = None;
        if hdc != 0 && bitmap != 0 && !bits.is_null() {
            let old = SelectObject(hdc, bitmap);
            // Sentinel background: GDI does not preserve the icon's alpha
            // channel in a DIB, so anything still equal to the sentinel after
            // DrawIconEx was transparent.
            const SENTINEL: u32 = 0x0003_0201; // COLORREF(1,2,3) => B=3,G=2,R=1
            let brush = CreateSolidBrush(SENTINEL);
            let full = RECT::new(0, 0, SIZE, SIZE);
            FillRect(hdc, &full, brush);
            DeleteObject(brush);
            DrawIconEx(hdc, 0, 0, icon, SIZE, SIZE, 0, 0, DI_NORMAL);
            let mut pixels =
                std::slice::from_raw_parts(bits as *const u8, (SIZE * SIZE * 4) as usize).to_vec();
            for pixel in pixels.chunks_exact_mut(4) {
                let transparent = pixel[0] == 3 && pixel[1] == 2 && pixel[2] == 1;
                pixel[3] = if transparent { 0 } else { 255 };
            }
            result = Some(pixels);
            SelectObject(hdc, old);
        }
        if bitmap != 0 {
            DeleteObject(bitmap);
        }
        if hdc != 0 {
            DeleteDC(hdc);
        }
        ReleaseDC(0, screen);
        result
    }
}

/// The icon key for a result. Apps are per-path, files are per-extension,
/// folders share one icon. Settings pages draw a glyph per category instead:
/// the one Settings app icon would look the same on every row.
fn key_for_hit(hit: &SearchHit) -> Option<IconKey> {
    match hit.source() {
        Source::Search | Source::Setting => None,
        Source::App => hit
            .item
            .path
            .clone()
            .or_else(|| match &hit.item.action {
                Action::OpenPath(path) => Some(path.clone()),
                Action::OpenUri(_) | Action::SetQuery(_) => None,
            })
            .map(if present::is_command(hit) {
                IconKey::Command
            } else {
                IconKey::Path
            }),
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
