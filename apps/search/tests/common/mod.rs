//! Shared test support: a fake Everything IPC window.
//!
//! This is a test double for voidtools Everything's window-message interface.
//! It lets both the library integration test and the end-to-end GUI test
//! exercise the real WM_COPYDATA request/reply path without installing
//! Anything or indexing the disk.
#![allow(dead_code)]

use std::ffi::c_void;
use std::sync::mpsc;
use std::time::Duration;

pub type HWND = isize;

pub const WM_USER: u32 = 0x0400;
pub const WM_COPYDATA: u32 = 0x004A;
pub const WM_QUIT: u32 = 0x0012;

const REQUEST_FULL_PATH: u32 = 0x4;
const REQUEST_SIZE: u32 = 0x10;
const REQUEST_DATE_MODIFIED: u32 = 0x40;
const REQUEST_ATTRIBUTES: u32 = 0x100;

#[repr(C)]
struct WndClassW {
    style: u32,
    lpfn_wnd_proc: Option<unsafe extern "system" fn(HWND, u32, usize, isize) -> isize>,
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
    hwnd: HWND,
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
        parent: HWND,
        menu: isize,
        instance: isize,
        param: *mut c_void,
    ) -> HWND;
    fn DefWindowProcW(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize;
    fn GetMessageW(msg: *mut Msg, hwnd: HWND, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn PostMessageW(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> i32;
    fn SendMessageW(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> isize;
}

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn encode_string(out: &mut Vec<u8>, text: &str) {
    let units: Vec<u16> = text.encode_utf16().collect();
    out.extend_from_slice(&(units.len() as u32).to_le_bytes());
    for unit in units {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out.extend_from_slice(&0u16.to_le_bytes());
}

/// Build a synthetic EVERYTHING_IPC_LIST2 reply.
pub fn build_list2(items: &[(&str, u64, u32)], request_flags: u32) -> Vec<u8> {
    let mut blobs: Vec<Vec<u8>> = Vec::new();
    for (path, size, attributes) in items {
        let mut blob = Vec::new();
        if request_flags & REQUEST_FULL_PATH != 0 {
            encode_string(&mut blob, path);
        }
        if request_flags & REQUEST_SIZE != 0 {
            blob.extend_from_slice(&size.to_le_bytes());
        }
        if request_flags & REQUEST_DATE_MODIFIED != 0 {
            let filetime = 116_444_736_000_000_000u64 + 1_700_000_000 * 10_000_000;
            blob.extend_from_slice(&filetime.to_le_bytes());
        }
        if request_flags & REQUEST_ATTRIBUTES != 0 {
            blob.extend_from_slice(&attributes.to_le_bytes());
        }
        blobs.push(blob);
    }
    let mut out = Vec::new();
    out.extend_from_slice(&(items.len() as u32).to_le_bytes());
    out.extend_from_slice(&(items.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&request_flags.to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes());
    let mut data_offset = 20 + items.len() * 8;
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

fn search_text(query: &[u8]) -> String {
    // Header is 7 DWORDs, then UTF-16 search text.
    let units: Vec<u16> = query[28..]
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .take_while(|unit| *unit != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

unsafe extern "system" fn fake_wnd_proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_USER => match wp {
            1 => 4,   // minor version
            401 => 1, // db loaded
            _ => 0,
        },
        WM_COPYDATA => {
            let copy = &*(lp as *const CopyDataStruct);
            let query = std::slice::from_raw_parts(copy.lp_data as *const u8, copy.cb_data as usize);
            let reply_hwnd = u32::from_le_bytes(query[0..4].try_into().unwrap()) as HWND;
            let reply_id = u32::from_le_bytes(query[4..8].try_into().unwrap());
            let request_flags = u32::from_le_bytes(query[20..24].try_into().unwrap());
            let search = search_text(query);
            let items: Vec<(&str, u64, u32)> = match search.as_str() {
                "report" => vec![(r"C:\fake\report.txt", 42, 0)],
                "folder" => vec![(r"C:\fake\a folder", 0, 0x10)],
                "slow" => vec![(r"C:\fake\slow.txt", 1, 0)],
                _ => vec![],
            };
            let reply = build_list2(&items, request_flags);
            if search == "slow" {
                // Reply from another thread so the synchronous SendMessage
                // returns immediately; the client then waits with cancel checks.
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(250));
                    let cds = CopyDataStruct {
                        dw_data: reply_id as usize,
                        cb_data: reply.len() as u32,
                        lp_data: reply.as_ptr() as *mut c_void,
                    };
                    unsafe {
                        SendMessageW(reply_hwnd, WM_COPYDATA, 0, &cds as *const _ as isize);
                    }
                });
                return 1;
            }
            let cds = CopyDataStruct {
                dw_data: reply_id as usize,
                cb_data: reply.len() as u32,
                lp_data: reply.as_ptr() as *mut c_void,
            };
            SendMessageW(reply_hwnd, WM_COPYDATA, 0, &cds as *const _ as isize);
            1
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// A live fake Everything IPC window on its own message-loop thread.
pub struct FakeServer {
    hwnd: HWND,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl FakeServer {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel::<HWND>();
        let thread = std::thread::spawn(move || {
            let class = wide("LyfeSearchFakeEverything");
            unsafe {
                let wc = WndClassW {
                    style: 0,
                    lpfn_wnd_proc: Some(fake_wnd_proc),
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
                let hwnd = CreateWindowExW(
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
                );
                let _ = tx.send(hwnd);
                if hwnd == 0 {
                    return;
                }
                let mut msg: Msg = std::mem::zeroed();
                while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        });
        let hwnd = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_ne!(hwnd, 0, "fake Everything window was not created");
        Self {
            hwnd,
            thread: Some(thread),
        }
    }

    pub fn hwnd(&self) -> isize {
        self.hwnd
    }
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        unsafe { PostMessageW(self.hwnd, WM_QUIT, 0, 0) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
