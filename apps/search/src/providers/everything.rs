//! Optional file-index integration with Everything (voidtools).
//!
//! We do not bundle, install or index anything ourselves. If Everything is
//! running, we talk to its documented window-message IPC interface, which
//! reuses its existing index (no duplicate indexing, no service of our own).
//! If it is absent, the engine falls back to the bounded scanner.
//!
//! Protocol references:
//! - voidtools Everything SDK (`Everything.h`): WM_COPYDATA query/reply
//!   structures. The SDK itself is not redistributed here.
//! - `everything-ipc` 0.1.4, MIT, https://github.com/Chaoses-Ib/IbEverythingLib
//!   was used as an independent cross-check of the wire structs. No code is
//!   copied from it; this module is a small independent client.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, Once, OnceLock};
use std::time::{Duration, Instant};

use crate::cancel::CancelToken;
use crate::model::FileHit;

// ---------------------------------------------------------------------------
// Wire constants (Everything SDK)
// ---------------------------------------------------------------------------

const WM_USER: u32 = 0x0400;
const WM_COPYDATA: u32 = 0x004A;
const WM_QUIT: u32 = 0x0012;

const IPC_GET_MINOR_VERSION: usize = 1;
const IPC_IS_DB_LOADED: usize = 401;
const IPC_COPYDATA_QUERY2W: usize = 18;

const REQUEST_FULL_PATH: u32 = 0x0000_0004;
const REQUEST_SIZE: u32 = 0x0000_0010;
const REQUEST_DATE_MODIFIED: u32 = 0x0000_0040;
const REQUEST_ATTRIBUTES: u32 = 0x0000_0100;
const REQUEST_FLAGS: u32 =
    REQUEST_FULL_PATH | REQUEST_SIZE | REQUEST_DATE_MODIFIED | REQUEST_ATTRIBUTES;

const SORT_NAME_ASCENDING: u32 = 1;
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x0010;

/// Reject absurd replies from a misbehaving server before copying them.
const MAX_REPLY_BYTES: u32 = 8 * 1024 * 1024;
const QUERY_TIMEOUT: Duration = Duration::from_millis(2000);

/// IPC classes used by Everything 1.4/1.5.
const IPC_CLASSES: [&str; 2] = [
    "EVERYTHING_TASKBAR_NOTIFICATION",
    "EVERYTHING_TASKBAR_NOTIFICATION_(1.5a)",
];

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EverythingError {
    /// Everything is not running or its database is not ready.
    NotAvailable,
    /// The query did not complete in time.
    Timeout,
    /// A newer query superseded this one.
    Cancelled,
    /// The reply could not be parsed safely.
    BadResponse,
}

impl std::fmt::Display for EverythingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EverythingError::NotAvailable => f.write_str("Everything is not available"),
            EverythingError::Timeout => f.write_str("Everything query timed out"),
            EverythingError::Cancelled => f.write_str("Everything query cancelled"),
            EverythingError::BadResponse => f.write_str("Everything returned a bad response"),
        }
    }
}

impl std::error::Error for EverythingError {}

/// A client for Everything's WM_COPYDATA IPC.
///
/// Owns one hidden reply window on a dedicated message-loop thread. Cheap at
/// idle (the thread blocks in `GetMessage`), so it is created once by the UI
/// and shared with query workers.
pub struct EverythingClient {
    state: Arc<ReplyState>,
    reply: ReplyWindow,
    /// Tests pin a fake server window; production discovers Everything.
    pinned_ipc: Option<isize>,
    next_id: AtomicU32,
    query_lock: Mutex<()>,
}

impl std::fmt::Debug for EverythingClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EverythingClient")
            .field("reply_hwnd", &self.reply.hwnd)
            .field("pinned", &self.pinned_ipc.is_some())
            .finish()
    }
}

impl EverythingClient {
    /// Connect to a running Everything, if any. Returns `None` when absent or
    /// still loading its database.
    pub fn connect() -> Option<Self> {
        let ipc = find_ipc_window()?;
        if !ipc_is_ready(ipc) {
            return None;
        }
        Self::with_ipc_window(ipc).ok()
    }

    /// Connect to a specific IPC window (used by tests with a fake server).
    pub fn with_ipc_window(ipc: isize) -> Result<Self, EverythingError> {
        if ipc == 0 {
            return Err(EverythingError::NotAvailable);
        }
        let state = Arc::new(ReplyState::default());
        let reply = ReplyWindow::new(Arc::clone(&state))?;
        Ok(Self {
            state,
            reply,
            pinned_ipc: Some(ipc),
            next_id: AtomicU32::new(0),
            query_lock: Mutex::new(()),
        })
    }

    /// True when an Everything IPC window is present and its DB is loaded.
    pub fn available(&self) -> bool {
        match self.ipc_window() {
            Some(ipc) => ipc_is_ready(ipc),
            None => false,
        }
    }

    fn ipc_window(&self) -> Option<isize> {
        match self.pinned_ipc {
            Some(hwnd) => Some(hwnd),
            None => find_ipc_window(),
        }
    }

    /// Query the existing index. `text` is passed to Everything verbatim, so
    /// its operators (`ext:`, `dm:`, `|`, ...) keep working.
    pub fn query(
        &self,
        text: &str,
        limit: u32,
        cancel: &CancelToken,
    ) -> Result<Vec<FileHit>, EverythingError> {
        if text.trim().is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let _guard = self.lock_query(cancel).ok_or(EverythingError::Cancelled)?;
        let ipc = self.ipc_window().ok_or(EverythingError::NotAvailable)?;
        if !ipc_is_ready(ipc) {
            return Err(EverythingError::NotAvailable);
        }

        let id = self.next_id.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        let (sender, receiver) = mpsc::channel();
        self.state.register(id, sender);

        let buffer = build_query(self.reply.hwnd as u32, id, text, limit);
        let copy = CopyDataStruct {
            dw_data: IPC_COPYDATA_QUERY2W,
            cb_data: buffer.len() as u32,
            lp_data: buffer.as_ptr() as *mut c_void,
        };
        let sent = unsafe {
            SendMessageW(
                ipc,
                WM_COPYDATA,
                self.reply.hwnd as usize,
                &copy as *const CopyDataStruct as isize,
            )
        };
        if sent == 0 {
            self.state.cancel(id);
            return Err(EverythingError::NotAvailable);
        }

        let deadline = Instant::now() + QUERY_TIMEOUT;
        loop {
            if cancel.is_cancelled() {
                self.state.cancel(id);
                return Err(EverythingError::Cancelled);
            }
            let now = Instant::now();
            if now >= deadline {
                self.state.cancel(id);
                return Err(EverythingError::Timeout);
            }
            let wait = (deadline - now).min(Duration::from_millis(20));
            match receiver.recv_timeout(wait) {
                Ok(data) => return parse_list2(&data, limit as usize),
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return Err(EverythingError::Cancelled),
            }
        }
    }

    /// Serialize queries without ever blocking a UI thread; a hung Everything
    /// cannot pile up worker threads for more than a few seconds.
    fn lock_query(&self, cancel: &CancelToken) -> Option<std::sync::MutexGuard<'_, ()>> {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if cancel.is_cancelled() {
                return None;
            }
            match self.query_lock.try_lock() {
                Ok(guard) => return Some(guard),
                Err(std::sync::TryLockError::Poisoned(poisoned)) => return Some(poisoned.into_inner()),
                Err(std::sync::TryLockError::WouldBlock) => {
                    if Instant::now() >= deadline {
                        return None;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
    }
}

/// Find Everything's IPC window, if it is running.
pub fn find_ipc_window() -> Option<isize> {
    for class in IPC_CLASSES {
        let class = wide(class);
        let hwnd = unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) };
        if hwnd != 0 {
            return Some(hwnd);
        }
    }
    None
}

fn ipc_is_ready(hwnd: isize) -> bool {
    unsafe {
        let minor = SendMessageW(hwnd, WM_USER, IPC_GET_MINOR_VERSION, 0);
        if minor < 4 {
            return false;
        }
        SendMessageW(hwnd, WM_USER, IPC_IS_DB_LOADED, 0) != 0
    }
}

// ---------------------------------------------------------------------------
// Query encoding and reply parsing (pure, unit-tested)
// ---------------------------------------------------------------------------

/// Build an `EVERYTHING_IPC_QUERY2` payload: 7 little-endian DWORDs followed by
/// the UTF-16 search string and a NUL terminator.
pub fn build_query(reply_hwnd: u32, reply_id: u32, search: &str, limit: u32) -> Vec<u8> {
    let units: Vec<u16> = search.encode_utf16().collect();
    let mut buffer = Vec::with_capacity(30 + units.len() * 2);
    for value in [
        reply_hwnd,
        reply_id,
        0, // search flags: Everything defaults
        0, // offset
        limit,
        REQUEST_FLAGS,
        SORT_NAME_ASCENDING,
    ] {
        buffer.extend_from_slice(&value.to_le_bytes());
    }
    for unit in units {
        buffer.extend_from_slice(&unit.to_le_bytes());
    }
    buffer.extend_from_slice(&0u16.to_le_bytes());
    buffer
}

#[derive(Clone, Copy)]
enum FieldType {
    Str,
    Size,
    Date,
    Dword,
}

/// Canonical field order from `Everything.h`. The reply stores requested
/// fields in this order, so parsing must walk all known flags, not only the
/// ones we asked for.
const FIELD_ORDER: &[(u32, FieldType)] = &[
    (0x0000_0001, FieldType::Str),  // file name
    (0x0000_0002, FieldType::Str),  // path
    (0x0000_0004, FieldType::Str),  // full path and file name
    (0x0000_0008, FieldType::Str),  // extension
    (0x0000_0010, FieldType::Size), // size
    (0x0000_0020, FieldType::Date), // date created
    (0x0000_0040, FieldType::Date), // date modified
    (0x0000_0080, FieldType::Date), // date accessed
    (0x0000_0100, FieldType::Dword), // attributes
    (0x0000_0200, FieldType::Str),  // file list file name
    (0x0000_0400, FieldType::Dword), // run count
    (0x0000_0800, FieldType::Date), // date run
    (0x0000_1000, FieldType::Date), // date recently changed
    (0x0000_2000, FieldType::Str),  // highlighted file name
    (0x0000_4000, FieldType::Str),  // highlighted path
    (0x0000_8000, FieldType::Str),  // highlighted full path
];

fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset.checked_add(4)?)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn read_u64(data: &[u8], offset: usize) -> Option<u64> {
    let bytes = data.get(offset..offset.checked_add(8)?)?;
    let mut value = [0u8; 8];
    value.copy_from_slice(bytes);
    Some(u64::from_le_bytes(value))
}

/// Read a length-prefixed UTF-16 string (`u32 len`, `len` units, NUL).
fn read_wide_string(data: &[u8], offset: usize, end: usize) -> Option<(String, usize)> {
    let len = read_u32(data, offset)? as usize;
    if len > 32_768 {
        return None;
    }
    let chars_end = offset.checked_add(4)?.checked_add(len.checked_mul(2)?)?;
    let nul_end = chars_end.checked_add(2)?;
    if nul_end > end || nul_end > data.len() {
        return None;
    }
    let units: Vec<u16> = (0..len)
        .map(|i| {
            let at = offset + 4 + i * 2;
            u16::from_le_bytes([data[at], data[at + 1]])
        })
        .collect();
    Some((String::from_utf16_lossy(&units), nul_end))
}

fn filetime_to_unix(filetime: u64) -> Option<u64> {
    // 100-ns intervals since 1601-01-01.
    const EPOCH_DIFFERENCE: u64 = 116_444_736_000_000_000;
    if filetime < EPOCH_DIFFERENCE {
        return None;
    }
    Some((filetime - EPOCH_DIFFERENCE) / 10_000_000)
}

/// Parse an `EVERYTHING_IPC_LIST2` reply. Every offset and length is bounds
/// checked; malformed items are skipped rather than trusted.
pub fn parse_list2(data: &[u8], limit: usize) -> Result<Vec<FileHit>, EverythingError> {
    let available = read_u32(data, 4).ok_or(EverythingError::BadResponse)? as usize;
    let request_flags = read_u32(data, 12).ok_or(EverythingError::BadResponse)?;
    let count = available.min(limit).min(10_000);
    if count == 0 {
        return Ok(Vec::new());
    }
    let items_start = 20usize;
    if data.len() < items_start + count * 8 {
        return Err(EverythingError::BadResponse);
    }
    let offset_of = |index: usize| -> Option<u32> {
        read_u32(data, items_start + index * 8 + 4)
    };

    let mut hits = Vec::with_capacity(count);
    for index in 0..count {
        let start = offset_of(index).ok_or(EverythingError::BadResponse)? as usize;
        let end = if index + 1 < count {
            offset_of(index + 1).unwrap_or(data.len() as u32) as usize
        } else {
            data.len()
        };
        if start >= data.len() || end > data.len() || start >= end {
            continue;
        }
        let mut cursor = start;
        let mut full_path: Option<String> = None;
        let mut name: Option<String> = None;
        let mut parent: Option<String> = None;
        let mut size = 0u64;
        let mut modified = None;
        let mut attributes = 0u32;
        let mut ok = true;
        for (flag, field_type) in FIELD_ORDER {
            if request_flags & flag == 0 {
                continue;
            }
            match field_type {
                FieldType::Str => match read_wide_string(data, cursor, end) {
                    Some((text, next)) => {
                        match *flag {
                            0x1 => name = Some(text),
                            0x2 => parent = Some(text),
                            0x4 => full_path = Some(text),
                            _ => {}
                        }
                        cursor = next;
                    }
                    None => {
                        ok = false;
                        break;
                    }
                },
                FieldType::Size => match read_u64(data, cursor) {
                    Some(value) => {
                        if *flag == REQUEST_SIZE {
                            size = value;
                        }
                        cursor += 8;
                    }
                    None => {
                        ok = false;
                        break;
                    }
                },
                FieldType::Date => match read_u64(data, cursor) {
                    Some(value) => {
                        if *flag == REQUEST_DATE_MODIFIED {
                            modified = filetime_to_unix(value);
                        }
                        cursor += 8;
                    }
                    None => {
                        ok = false;
                        break;
                    }
                },
                FieldType::Dword => match read_u32(data, cursor) {
                    Some(value) => {
                        if *flag == REQUEST_ATTRIBUTES {
                            attributes = value;
                        }
                        cursor += 4;
                    }
                    None => {
                        ok = false;
                        break;
                    }
                },
            }
        }
        if !ok {
            continue;
        }
        let path = match (full_path, name, parent) {
            (Some(path), _, _) => path,
            (None, Some(name), Some(parent)) => {
                if parent.ends_with('\\') {
                    format!("{parent}{name}")
                } else {
                    format!("{parent}\\{name}")
                }
            }
            _ => continue,
        };
        if path.is_empty() {
            continue;
        }
        hits.push(FileHit {
            path: std::path::PathBuf::from(path),
            is_dir: attributes & FILE_ATTRIBUTE_DIRECTORY != 0,
            size,
            modified,
        });
    }
    Ok(hits)
}

// ---------------------------------------------------------------------------
// Reply window (own message-loop thread)
// ---------------------------------------------------------------------------

#[derive(Default)]
struct ReplyState {
    pending: Mutex<HashMap<u32, mpsc::Sender<Vec<u8>>>>,
}

impl ReplyState {
    fn register(&self, id: u32, sender: mpsc::Sender<Vec<u8>>) {
        let mut pending = self.pending.lock().unwrap_or_else(|p| p.into_inner());
        pending.insert(id, sender);
    }

    fn cancel(&self, id: u32) {
        let mut pending = self.pending.lock().unwrap_or_else(|p| p.into_inner());
        pending.remove(&id);
    }

    fn complete(&self, id: u32, data: Vec<u8>) {
        let sender = {
            let mut pending = self.pending.lock().unwrap_or_else(|p| p.into_inner());
            pending.remove(&id)
        };
        if let Some(sender) = sender {
            let _ = sender.send(data);
        }
    }
}

struct ReplyWindow {
    hwnd: isize,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl ReplyWindow {
    fn new(state: Arc<ReplyState>) -> Result<Self, EverythingError> {
        let (tx, rx) = mpsc::channel::<isize>();
        let thread = std::thread::Builder::new()
            .name("everything-ipc".into())
            .spawn(move || reply_thread(state, tx))
            .map_err(|_| EverythingError::NotAvailable)?;
        match rx.recv_timeout(Duration::from_secs(2)) {
            Ok(hwnd) if hwnd != 0 => Ok(Self {
                hwnd,
                thread: Some(thread),
            }),
            _ => Err(EverythingError::NotAvailable),
        }
    }
}

impl Drop for ReplyWindow {
    fn drop(&mut self) {
        if let Some(thread) = self.thread.take() {
            unsafe {
                PostMessageW(self.hwnd, WM_QUIT, 0, 0);
            }
            let _ = thread.join();
        }
    }
}

fn reply_thread(state: Arc<ReplyState>, ready: mpsc::Sender<isize>) {
    register_reply_class();
    let class = reply_class_name();
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            std::ptr::null(),
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
        )
    };
    if hwnd == 0 {
        let _ = ready.send(0);
        return;
    }
    let state_raw = Arc::into_raw(Arc::clone(&state)) as isize;
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_raw);
    }
    let _ = ready.send(hwnd);

    unsafe {
        let mut msg: Msg = std::mem::zeroed();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        DestroyWindow(hwnd);
        if raw != 0 {
            drop(Arc::from_raw(raw as *const ReplyState));
        }
    }
}

fn reply_class_name() -> &'static [u16] {
    static NAME: OnceLock<Vec<u16>> = OnceLock::new();
    NAME.get_or_init(|| wide("LyfeSearchEverythingReply"))
}

fn register_reply_class() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let class = reply_class_name();
        let wc = WndClassW {
            style: 0,
            lpfn_wnd_proc: Some(reply_wnd_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: GetModuleHandleW(std::ptr::null()),
            h_icon: 0,
            h_cursor: 0,
            hbr_background: 0,
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: class.as_ptr(),
        };
        RegisterClassW(&wc);
    });
}

unsafe extern "system" fn reply_wnd_proc(
    hwnd: isize,
    message: u32,
    w_param: usize,
    l_param: isize,
) -> isize {
    if message == WM_COPYDATA {
        let copy = &*(l_param as *const CopyDataStruct);
        let id = copy.dw_data as u32;
        let payload = if copy.lp_data.is_null()
            || copy.cb_data == 0
            || copy.cb_data > MAX_REPLY_BYTES
        {
            Vec::new()
        } else {
            std::slice::from_raw_parts(copy.lp_data as *const u8, copy.cb_data as usize).to_vec()
        };
        // Tell Everything we took a copy before the buffer goes away.
        ReplyMessage(1);
        let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
        if raw != 0 {
            let state = &*(raw as *const ReplyState);
            state.complete(id, payload);
        }
        return 1;
    }
    DefWindowProcW(hwnd, message, w_param, l_param)
}

// ---------------------------------------------------------------------------
// Minimal Win32 FFI
// ---------------------------------------------------------------------------

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

const GWLP_USERDATA: i32 = -21;

#[repr(C)]
struct WndClassW {
    style: u32,
    lpfn_wnd_proc: Option<unsafe extern "system" fn(isize, u32, usize, isize) -> isize>,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: isize,
    h_icon: isize,
    h_cursor: isize,
    hbr_background: isize,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
}

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct Msg {
    hwnd: isize,
    message: u32,
    w_param: usize,
    l_param: isize,
    time: u32,
    pt: Point,
}

#[repr(C)]
struct CopyDataStruct {
    dw_data: usize,
    cb_data: u32,
    lp_data: *mut c_void,
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(class: *const WndClassW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: isize,
        menu: isize,
        instance: isize,
        param: *mut c_void,
    ) -> isize;
    fn DefWindowProcW(hwnd: isize, msg: u32, wp: usize, lp: isize) -> isize;
    fn DestroyWindow(hwnd: isize) -> i32;
    fn GetMessageW(msg: *mut Msg, hwnd: isize, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn PostMessageW(hwnd: isize, msg: u32, wp: usize, lp: isize) -> i32;
    fn SendMessageW(hwnd: isize, msg: u32, wp: usize, lp: isize) -> isize;
    fn ReplyMessage(result: isize) -> i32;
    fn SetWindowLongPtrW(hwnd: isize, index: i32, value: isize) -> isize;
    fn GetWindowLongPtrW(hwnd: isize, index: i32) -> isize;
    fn FindWindowW(class_name: *const u16, window_name: *const u16) -> isize;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> isize;
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_string(out: &mut Vec<u8>, text: &str) {
        let units: Vec<u16> = text.encode_utf16().collect();
        out.extend_from_slice(&(units.len() as u32).to_le_bytes());
        for unit in units {
            out.extend_from_slice(&unit.to_le_bytes());
        }
        out.extend_from_slice(&0u16.to_le_bytes());
    }

    /// Build a synthetic EVERYTHING_IPC_LIST2 reply for one requested layout.
    fn build_list2(items: &[(&str, u64, u64, u32)], request_flags: u32) -> Vec<u8> {
        let mut blobs: Vec<Vec<u8>> = Vec::new();
        for (path, size, modified, attributes) in items {
            let mut blob = Vec::new();
            if request_flags & REQUEST_FULL_PATH != 0 {
                encode_string(&mut blob, path);
            }
            if request_flags & REQUEST_SIZE != 0 {
                blob.extend_from_slice(&size.to_le_bytes());
            }
            if request_flags & REQUEST_DATE_MODIFIED != 0 {
                blob.extend_from_slice(&modified.to_le_bytes());
            }
            if request_flags & REQUEST_ATTRIBUTES != 0 {
                blob.extend_from_slice(&attributes.to_le_bytes());
            }
            blobs.push(blob);
        }
        let header = 20usize;
        let items_len = items.len() * 8;
        let mut out = Vec::new();
        out.extend_from_slice(&(items.len() as u32).to_le_bytes());
        out.extend_from_slice(&(items.len() as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&request_flags.to_le_bytes());
        out.extend_from_slice(&SORT_NAME_ASCENDING.to_le_bytes());
        let mut data_offset = header + items_len;
        for blob in &blobs {
            out.extend_from_slice(&request_flags.to_le_bytes());
            out.extend_from_slice(&(data_offset as u32).to_le_bytes());
            data_offset += blob.len();
        }
        for blob in &blobs {
            out.extend_from_slice(blob);
        }
        out
    }

    fn filetime(unix: u64) -> u64 {
        116_444_736_000_000_000 + unix * 10_000_000
    }

    #[test]
    fn query_encoding_matches_the_sdk_layout() {
        let buffer = build_query(0x1234, 7, "report", 16);
        assert_eq!(&buffer[0..4], &0x1234u32.to_le_bytes());
        assert_eq!(&buffer[4..8], &7u32.to_le_bytes());
        assert_eq!(&buffer[8..12], &0u32.to_le_bytes());
        assert_eq!(&buffer[16..20], &16u32.to_le_bytes());
        assert_eq!(&buffer[20..24], &REQUEST_FLAGS.to_le_bytes());
        assert_eq!(&buffer[24..28], &SORT_NAME_ASCENDING.to_le_bytes());
        // "report" + NUL
        assert_eq!(buffer.len(), 28 + 6 * 2 + 2);
        assert_eq!(&buffer[buffer.len() - 2..], &0u16.to_le_bytes());
    }

    #[test]
    fn parses_full_path_size_date_and_attributes() {
        let data = build_list2(
            &[
                (r"C:\Users\me\report.pdf", 1234, filetime(1_700_000_000), 0),
                (r"C:\Users\me\docs", 0, filetime(1_600_000_000), FILE_ATTRIBUTE_DIRECTORY),
            ],
            REQUEST_FLAGS,
        );
        let hits = parse_list2(&data, 10).unwrap();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].path, std::path::PathBuf::from(r"C:\Users\me\report.pdf"));
        assert!(!hits[0].is_dir);
        assert_eq!(hits[0].size, 1234);
        assert_eq!(hits[0].modified, Some(1_700_000_000));
        assert!(hits[1].is_dir);
    }

    #[test]
    fn limit_caps_parsed_items() {
        let items: Vec<(String, u64, u64, u32)> = (0..10)
            .map(|i| (format!(r"C:\f{i}.txt"), i as u64, filetime(1_700_000_000), 0))
            .collect();
        let refs: Vec<(&str, u64, u64, u32)> = items
            .iter()
            .map(|(p, s, m, a)| (p.as_str(), *s, *m, *a))
            .collect();
        let data = build_list2(&refs, REQUEST_FLAGS);
        assert_eq!(parse_list2(&data, 3).unwrap().len(), 3);
    }

    #[test]
    fn truncated_header_is_rejected() {
        assert_eq!(parse_list2(&[1, 2, 3], 10), Err(EverythingError::BadResponse));
    }

    #[test]
    fn truncated_item_data_is_skipped_not_read_out_of_bounds() {
        let mut data = build_list2(&[(r"C:\a.txt", 1, filetime(1), 0)], REQUEST_FLAGS);
        data.truncate(data.len() - 3);
        let hits = parse_list2(&data, 10).unwrap();
        assert!(hits.is_empty());
    }

    #[test]
    fn absurd_string_length_is_rejected() {
        let mut data = build_list2(&[(r"C:\a.txt", 1, filetime(1), 0)], REQUEST_FULL_PATH);
        // Corrupt the string length of the first item to something huge.
        let item_data = 20 + 8;
        data[item_data..item_data + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        let hits = parse_list2(&data, 10).unwrap();
        assert!(hits.is_empty());
    }

    #[test]
    fn empty_reply_is_empty() {
        let data = build_list2(&[], REQUEST_FLAGS);
        assert!(parse_list2(&data, 10).unwrap().is_empty());
    }

    #[test]
    fn filetime_conversion_is_saturated() {
        assert_eq!(filetime_to_unix(0), None);
        assert_eq!(filetime_to_unix(116_444_736_000_000_000), Some(0));
    }

    #[test]
    fn class_names_are_null_terminated_utf16() {
        let wide = wide("EVERYTHING_TASKBAR_NOTIFICATION");
        assert_eq!(wide.last(), Some(&0));
        assert_eq!(wide.len(), "EVERYTHING_TASKBAR_NOTIFICATION".len() + 1);
    }
}
