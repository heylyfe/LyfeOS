#![allow(unsafe_code)]

use super::dib::Dib;
use crate::{BackendError, DecodedImage, Theme};
use std::thread;
use std::time::Duration;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

const CF_DIB: u32 = 8;
const OPEN_ATTEMPTS: usize = 5;

pub fn copy_image(hwnd: HWND, image: &DecodedImage, theme: Theme) -> Result<(), BackendError> {
    let bytes = Dib::from_image(image, theme)?.clipboard_bytes();
    let mut memory = GlobalAllocation::new(&bytes)?;
    let _clipboard = open_clipboard(hwnd)?;
    unsafe { EmptyClipboard() }.map_err(|error| map_error("emptying the clipboard", error))?;
    unsafe { SetClipboardData(CF_DIB, Some(HANDLE(memory.handle.0))) }
        .map_err(|error| map_error("setting the DIB clipboard data", error))?;
    memory.disarm();
    Ok(())
}

struct ClipboardOpen;

impl Drop for ClipboardOpen {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

struct GlobalAllocation {
    handle: HGLOBAL,
    armed: bool,
}

impl GlobalAllocation {
    fn new(bytes: &[u8]) -> Result<Self, BackendError> {
        let handle = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) }
            .map_err(|error| map_error("allocating clipboard memory", error))?;
        let allocation = Self {
            handle,
            armed: true,
        };
        let pointer = unsafe { GlobalLock(handle) };
        if pointer.is_null() {
            return Err(BackendError::new("locking clipboard memory failed"));
        }
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer.cast::<u8>(), bytes.len());
            let _ = GlobalUnlock(handle);
        }
        Ok(allocation)
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for GlobalAllocation {
    fn drop(&mut self) {
        if self.armed {
            let _ = unsafe { GlobalFree(Some(self.handle)) };
        }
    }
}

fn open_clipboard(hwnd: HWND) -> Result<ClipboardOpen, BackendError> {
    let mut last_error = None;
    for attempt in 0..OPEN_ATTEMPTS {
        match unsafe { OpenClipboard(Some(hwnd)) } {
            Ok(()) => return Ok(ClipboardOpen),
            Err(error) => last_error = Some(error),
        }
        if attempt + 1 < OPEN_ATTEMPTS {
            thread::sleep(Duration::from_millis(50));
        }
    }
    Err(map_error(
        "opening the clipboard after five attempts",
        last_error.unwrap_or_else(windows::core::Error::from_thread),
    ))
}

fn map_error(operation: &str, error: windows::core::Error) -> BackendError {
    BackendError::new(format!("{operation}: {error}"))
}
