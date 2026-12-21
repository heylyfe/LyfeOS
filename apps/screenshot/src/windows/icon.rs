use crate::{icon_frame, ICON_SIZE};
use std::ptr::null;
use std::sync::OnceLock;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIcon, HICON};

static ICON: OnceLock<usize> = OnceLock::new();

pub fn handle() -> HICON {
    let handle = ICON.get_or_init(|| unsafe { create_icon() as usize });
    *handle as HICON
}

unsafe fn create_icon() -> HICON {
    let frame = icon_frame();
    let row_bytes = ICON_SIZE as usize * 4;
    let mut xor = Vec::with_capacity(frame.byte_len());
    for y in (0..ICON_SIZE as usize).rev() {
        let start = y * row_bytes;
        xor.extend_from_slice(&frame.pixels()[start..start + row_bytes]);
    }
    let and = vec![0_u8; ICON_SIZE as usize * 4];
    unsafe {
        CreateIcon(
            GetModuleHandleW(null()),
            ICON_SIZE as i32,
            ICON_SIZE as i32,
            1,
            32,
            and.as_ptr(),
            xor.as_ptr(),
        )
    }
}
