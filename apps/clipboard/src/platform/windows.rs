use std::ffi::c_void;
use std::ptr::null_mut;
use std::thread;
use std::time::Duration;
use zeroize::Zeroizing;

use super::{history_allowed, ClipboardBackend, ClipboardError, ClipboardSnapshot};
use crate::content::ClipboardContent;
use crate::theme::reduced_motion_from_system;

mod listener;

pub use listener::WindowsClipboardListener;

const CF_BITMAP: u32 = 2;
const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;
const GMEM_MOVEABLE: u32 = 0x0002;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
// The largest picture, and its header.
const MAX_CLIPBOARD_BYTES: usize = crate::content::MAX_IMAGE_BYTES + 4096;
const OPEN_ATTEMPTS: usize = 5;
const BI_RGB: u32 = 0;
const BI_BITFIELDS: u32 = 3;
const SPI_GETWORKAREA: u32 = 0x0030;
const SPI_GETANIMATION: u32 = 0x0048;
const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;

#[link(name = "user32")]
extern "system" {
    fn OpenClipboard(owner: *mut c_void) -> i32;
    fn CloseClipboard() -> i32;
    fn GetClipboardData(format: u32) -> *mut c_void;
    fn SetClipboardData(format: u32, memory: *mut c_void) -> *mut c_void;
    fn EmptyClipboard() -> i32;
    fn GetClipboardOwner() -> *mut c_void;
    fn GetWindowThreadProcessId(window: *mut c_void, process_id: *mut u32) -> u32;
    fn IsClipboardFormatAvailable(format: u32) -> i32;
    fn RegisterClipboardFormatW(name: *const u16) -> u32;
    fn SystemParametersInfoW(
        action: u32,
        parameter: u32,
        output: *mut c_void,
        update_profile: u32,
    ) -> i32;
    fn FindWindowExW(
        parent: *mut c_void,
        after: *mut c_void,
        class: *const u16,
        title: *const u16,
    ) -> *mut c_void;
    fn PostMessageW(window: *mut c_void, message: u32, wparam: usize, lparam: isize) -> i32;
    fn SendInput(count: u32, inputs: *const KeyInput, size: i32) -> u32;
}

/// `INPUT` holding a `KEYBDINPUT`; the union is as large as `MOUSEINPUT`.
#[repr(C)]
struct KeyInput {
    kind: u32,
    key: KeyEvent,
    rest_of_union: [u32; 2],
}

#[repr(C)]
struct KeyEvent {
    virtual_key: u16,
    scan_code: u16,
    flags: u32,
    time: u32,
    extra: usize,
}

#[link(name = "kernel32")]
extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
    fn GlobalLock(memory: *mut c_void) -> *mut c_void;
    fn GlobalUnlock(memory: *mut c_void) -> i32;
    fn GlobalFree(memory: *mut c_void) -> *mut c_void;
    fn GlobalSize(memory: *mut c_void) -> usize;
    fn OpenProcess(access: u32, inherit: i32, process_id: u32) -> *mut c_void;
    fn QueryFullProcessImageNameW(
        process: *mut c_void,
        flags: u32,
        image_name: *mut u16,
        size: *mut u32,
    ) -> i32;
    fn CloseHandle(handle: *mut c_void) -> i32;
    fn GetLastError() -> u32;
}

#[repr(C)]
#[derive(Default)]
struct WinRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct DropFiles {
    files: u32,
    x: i32,
    y: i32,
    non_client: i32,
    wide: i32,
}

#[repr(C)]
struct BitmapInfoHeader {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bit_count: u16,
    compression: u32,
    size_image: u32,
    x_pixels_per_meter: i32,
    y_pixels_per_meter: i32,
    colors_used: u32,
    important_colors: u32,
}

#[derive(Debug, Default)]
pub struct WindowsClipboard;

/// A file mapped read-only for as long as the process lives. Windows loads only
/// the pages that are read, so a large font costs what is drawn from it.
pub fn map_file(path: &std::path::Path) -> Option<&'static [u8]> {
    use std::os::windows::io::AsRawHandle;
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileMappingW(
            file: *mut c_void,
            security: *mut c_void,
            protect: u32,
            high: u32,
            low: u32,
            name: *const u16,
        ) -> *mut c_void;
        fn MapViewOfFile(
            mapping: *mut c_void,
            access: u32,
            high: u32,
            low: u32,
            bytes: usize,
        ) -> *mut c_void;
    }
    const PAGE_READONLY: u32 = 2;
    const FILE_MAP_READ: u32 = 4;
    let file = std::fs::File::open(path).ok()?;
    let length = usize::try_from(file.metadata().ok()?.len()).ok()?;
    // SAFETY: a read-only view of an open file. It is never unmapped, so the
    // slice stays valid; it keeps the file alive after the handles close.
    unsafe {
        let mapping = CreateFileMappingW(
            file.as_raw_handle().cast(),
            std::ptr::null_mut(),
            PAGE_READONLY,
            0,
            0,
            std::ptr::null(),
        );
        if mapping.is_null() {
            return None;
        }
        let view = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0);
        CloseHandle(mapping);
        (!view.is_null()).then(|| std::slice::from_raw_parts(view.cast::<u8>(), length))
    }
}

/// Runs the popup's update while it is hidden. Windows never asks a hidden
/// window to paint, and egui does all its work when it paints.
pub fn wake_popup() {
    const WM_PAINT: u32 = 0x000F;
    let title: Vec<u16> = "Clipboard\0".encode_utf16().collect();
    let mut window = std::ptr::null_mut();
    loop {
        // SAFETY: plain window queries, with a title that ends in a zero.
        unsafe {
            window = FindWindowExW(
                std::ptr::null_mut(),
                window,
                std::ptr::null(),
                title.as_ptr(),
            );
            if window.is_null() {
                return;
            }
            let mut process = 0;
            GetWindowThreadProcessId(window, &mut process);
            if process == std::process::id() {
                PostMessageW(window, WM_PAINT, 0, 0);
            }
        }
    }
}

/// Presses Ctrl+V in the window that has the focus. Windows ignores it for
/// apps that run as administrator; the item is on the clipboard either way.
pub fn press_paste() -> bool {
    const KEY_UP: u32 = 2;
    const SHIFT: u16 = 0x10;
    const CONTROL: u16 = 0x11;
    const ALT: u16 = 0x12;
    const V: u16 = 0x56;
    // The hotkey's own keys may still be down. Ctrl goes down first, so letting
    // go of Alt does not open a menu.
    let keys = [
        (CONTROL, 0),
        (ALT, KEY_UP),
        (SHIFT, KEY_UP),
        (V, 0),
        (V, KEY_UP),
        (CONTROL, KEY_UP),
    ];
    let inputs = keys.map(|(virtual_key, flags)| KeyInput {
        kind: 1,
        key: KeyEvent {
            virtual_key,
            scan_code: 0,
            flags,
            time: 0,
            extra: 0,
        },
        rest_of_union: [0; 2],
    });
    let size = std::mem::size_of::<KeyInput>() as i32;
    unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size) == inputs.len() as u32 }
}

/// Pastes into the window that gets the focus once the popup is hidden.
pub fn press_paste_after_hiding() -> thread::JoinHandle<()> {
    #[link(name = "user32")]
    extern "system" {
        fn GetForegroundWindow() -> *mut c_void;
    }
    thread::spawn(|| {
        for _ in 0..50 {
            thread::sleep(Duration::from_millis(20));
            let mut process = 0;
            // SAFETY: plain window queries; a null window leaves `process` at 0.
            unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
            if process != 0 && process != std::process::id() {
                thread::sleep(Duration::from_millis(50));
                press_paste();
                return;
            }
        }
    })
}

pub fn system_work_area() -> Option<(f32, f32)> {
    let mut rectangle = WinRect::default();
    let result = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            &mut rectangle as *mut WinRect as *mut c_void,
            0,
        )
    };
    (result != 0).then_some((
        (rectangle.right - rectangle.left).max(1) as f32,
        (rectangle.bottom - rectangle.top).max(1) as f32,
    ))
}

pub fn system_reduced_motion() -> bool {
    let mut animation_enabled = 0;
    let animation_result = unsafe {
        SystemParametersInfoW(
            SPI_GETANIMATION,
            0,
            &mut animation_enabled as *mut i32 as *mut c_void,
            0,
        )
    };
    let mut client_animation_enabled = 0;
    let client_result = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            &mut client_animation_enabled as *mut i32 as *mut c_void,
            0,
        )
    };
    reduced_motion_from_system(
        (animation_result != 0).then_some(animation_enabled != 0),
        (client_result != 0).then_some(client_animation_enabled != 0),
    )
}

impl ClipboardBackend for WindowsClipboard {
    fn read(&mut self) -> Result<Option<ClipboardSnapshot>, ClipboardError> {
        let _clipboard = open_clipboard()?;
        if clipboard_format_available("ExcludeClipboardContentFromMonitorProcessing")? {
            return Err(ClipboardError::ExcludedByOwner);
        }
        if clipboard_format_available("CanIncludeInClipboardHistory")? {
            let format = register_clipboard_format("CanIncludeInClipboardHistory")?;
            let answer = read_global_bytes(format).ok().flatten();
            if !history_allowed(answer.as_deref().map(Vec::as_slice)) {
                return Err(ClipboardError::ExcludedByOwner);
            }
        }
        let source_app = unsafe { clipboard_owner_path() };

        if clipboard_format_available("Rich Text Format")? {
            let format = register_clipboard_format("Rich Text Format")?;
            // Formatting that is too big or broken, a long Word document for
            // example, must not cost the text itself.
            let content = read_global_bytes(format).ok().flatten().and_then(|rtf| {
                let content = ClipboardContent::rich_text(read_text().ok()?, &rtf).ok()?;
                content.validate().is_ok().then_some(content)
            });
            if let Some(content) = content {
                return Ok(Some(ClipboardSnapshot {
                    content,
                    source_app,
                }));
            }
        }
        if clipboard_format_available("PNG")? {
            let format = register_clipboard_format("PNG")?;
            if let Some(png) = read_global_bytes(format)? {
                let image = image::load_from_memory(&png)
                    .map_err(|_| ClipboardError::InvalidData("invalid PNG clipboard image"))?
                    .to_rgba8();
                let (width, height) = image.dimensions();
                let content = ClipboardContent::image(width, height, image.as_raw())?;
                content.validate()?;
                return Ok(Some(ClipboardSnapshot {
                    content,
                    source_app,
                }));
            }
        }
        if unsafe { IsClipboardFormatAvailable(CF_HDROP) } != 0 {
            if let Some(bytes) = read_global_bytes(CF_HDROP)? {
                let paths = parse_file_list(&bytes)?;
                let content = ClipboardContent::files(paths);
                content.validate()?;
                return Ok(Some(ClipboardSnapshot {
                    content,
                    source_app,
                }));
            }
        }
        if unsafe { IsClipboardFormatAvailable(CF_DIB) } != 0 {
            if let Some(bytes) = read_global_bytes(CF_DIB)? {
                let content = parse_dib(&bytes)?;
                content.validate()?;
                return Ok(Some(ClipboardSnapshot {
                    content,
                    source_app,
                }));
            }
        }
        if unsafe { IsClipboardFormatAvailable(CF_BITMAP) } != 0 {
            return Err(ClipboardError::InvalidData(
                "bitmap-only clipboard data is unsupported; copy as DIB or PNG",
            ));
        }
        if unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT) } != 0 {
            let text = read_text()?;
            let content = ClipboardContent::Text(text);
            content.validate()?;
            return Ok(Some(ClipboardSnapshot {
                content,
                source_app,
            }));
        }
        Ok(None)
    }

    fn write(&mut self, content: &ClipboardContent) -> Result<(), ClipboardError> {
        content.validate()?;
        let formats = match content {
            ClipboardContent::Text(text) => vec![(CF_UNICODETEXT, wide_bytes(&wide_null(text)))],
            ClipboardContent::RichText(rich) => {
                let rtf = rich.decoded_rtf()?;
                vec![
                    (register_clipboard_format("Rich Text Format")?, rtf),
                    (CF_UNICODETEXT, wide_bytes(&wide_null(&rich.plain_text))),
                ]
            }
            ClipboardContent::Image(image) => {
                let rgba = image.decoded_rgba()?;
                vec![
                    // The one that keeps see-through parts.
                    (register_clipboard_format("PNG")?, image.png()?.to_vec()),
                    (CF_DIB, build_dib(image.width, image.height, &rgba)?),
                ]
            }
            ClipboardContent::Files(files) => {
                vec![(CF_HDROP, build_file_list(&files.paths)?)]
            }
        };
        let _clipboard = open_clipboard()?;
        if unsafe { EmptyClipboard() } == 0 {
            return Err(last_error("empty"));
        }
        for (format, bytes) in formats {
            set_global_bytes(format, &bytes)?;
        }
        Ok(())
    }
}

struct ClipboardOpen;

impl Drop for ClipboardOpen {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}

struct GlobalLockGuard(*mut c_void);

impl Drop for GlobalLockGuard {
    fn drop(&mut self) {
        unsafe {
            GlobalUnlock(self.0);
        }
    }
}

struct GlobalAllocation {
    memory: *mut c_void,
    armed: bool,
}

impl Drop for GlobalAllocation {
    fn drop(&mut self) {
        if self.armed {
            unsafe {
                GlobalFree(self.memory);
            }
        }
    }
}

struct ProcessHandle(*mut c_void);

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

fn open_clipboard() -> Result<ClipboardOpen, ClipboardError> {
    let mut code = 0;
    for attempt in 0..OPEN_ATTEMPTS {
        if unsafe { OpenClipboard(null_mut()) } != 0 {
            return Ok(ClipboardOpen);
        }
        code = unsafe { GetLastError() };
        if attempt + 1 < OPEN_ATTEMPTS {
            thread::sleep(Duration::from_millis(50));
        }
    }
    Err(ClipboardError::Os {
        operation: "open",
        code,
    })
}

fn last_error(operation: &'static str) -> ClipboardError {
    ClipboardError::Os {
        operation,
        code: unsafe { GetLastError() },
    }
}

fn wide_null(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn wide_bytes(value: &[u16]) -> Vec<u8> {
    value.iter().flat_map(|unit| unit.to_le_bytes()).collect()
}

fn register_clipboard_format(name: &str) -> Result<u32, ClipboardError> {
    let name = wide_null(name);
    let format = unsafe { RegisterClipboardFormatW(name.as_ptr()) };
    if format == 0 {
        Err(last_error("register format"))
    } else {
        Ok(format)
    }
}

fn clipboard_format_available(name: &str) -> Result<bool, ClipboardError> {
    let format = register_clipboard_format(name)?;
    Ok(unsafe { IsClipboardFormatAvailable(format) } != 0)
}

fn read_global_bytes(format: u32) -> Result<Option<Zeroizing<Vec<u8>>>, ClipboardError> {
    let memory = unsafe { GetClipboardData(format) };
    if memory.is_null() {
        return Ok(None);
    }
    let size = unsafe { GlobalSize(memory) };
    if size == 0 || size > MAX_CLIPBOARD_BYTES {
        return Err(ClipboardError::InvalidData(
            "clipboard format has an invalid or excessive size",
        ));
    }
    let pointer = unsafe { GlobalLock(memory) };
    if pointer.is_null() {
        return Err(last_error("lock"));
    }
    let _lock = GlobalLockGuard(memory);
    let bytes = unsafe { std::slice::from_raw_parts(pointer.cast::<u8>(), size) };
    Ok(Some(Zeroizing::new(bytes.to_vec())))
}

fn read_text() -> Result<String, ClipboardError> {
    let Some(bytes) = read_global_bytes(CF_UNICODETEXT)? else {
        return Ok(String::new());
    };
    if bytes.len() % 2 != 0 {
        return Err(ClipboardError::InvalidData("invalid UTF-16 byte length"));
    }
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
        .collect();
    let length = units
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(units.len());
    String::from_utf16(&units[..length])
        .map_err(|_| ClipboardError::InvalidData("clipboard text is not valid UTF-16"))
}

fn parse_file_list(bytes: &[u8]) -> Result<Vec<String>, ClipboardError> {
    let header_size = std::mem::size_of::<DropFiles>();
    if bytes.len() < header_size {
        return Err(ClipboardError::InvalidData("HDROP header is truncated"));
    }
    let header = unsafe { std::ptr::read_unaligned(bytes.as_ptr().cast::<DropFiles>()) };
    let offset = header.files as usize;
    if offset < header_size || offset >= bytes.len() {
        return Err(ClipboardError::InvalidData("HDROP path offset is invalid"));
    }
    let paths = if header.wide != 0 {
        parse_wide_paths(&bytes[offset..])?
    } else {
        bytes[offset..]
            .split(|byte| *byte == 0)
            .filter(|path| !path.is_empty())
            .map(|path| String::from_utf8_lossy(path).into_owned())
            .collect()
    };
    if paths.is_empty() {
        return Err(ClipboardError::InvalidData("HDROP contains no paths"));
    }
    Ok(paths)
}

fn parse_wide_paths(bytes: &[u8]) -> Result<Vec<String>, ClipboardError> {
    if bytes.len() % 2 != 0 {
        return Err(ClipboardError::InvalidData(
            "HDROP UTF-16 data is misaligned",
        ));
    }
    let mut paths = Vec::new();
    let mut current = Vec::new();
    for chunk in bytes.chunks_exact(2) {
        let unit = u16::from_le_bytes([chunk[0], chunk[1]]);
        if unit == 0 {
            if current.is_empty() {
                break;
            }
            paths.push(
                String::from_utf16(&current)
                    .map_err(|_| ClipboardError::InvalidData("HDROP path is not valid UTF-16"))?,
            );
            current.clear();
        } else {
            current.push(unit);
        }
    }
    Ok(paths)
}

fn parse_dib(bytes: &[u8]) -> Result<ClipboardContent, ClipboardError> {
    let header_size = std::mem::size_of::<BitmapInfoHeader>();
    if bytes.len() < header_size {
        return Err(ClipboardError::InvalidData("DIB header is truncated"));
    }
    let header = unsafe { std::ptr::read_unaligned(bytes.as_ptr().cast::<BitmapInfoHeader>()) };
    if (header.size as usize) < header_size
        || (header.size as usize) > bytes.len()
        || header.width <= 0
        || header.height == 0
        || header.height == i32::MIN
        || header.planes != 1
        || !matches!(header.bit_count, 24 | 32)
        || !matches!(header.compression, BI_RGB | BI_BITFIELDS)
    {
        return Err(ClipboardError::InvalidData("unsupported DIB header"));
    }
    let width = header.width as u32;
    let height = header.height.unsigned_abs();
    let bytes_per_pixel = (header.bit_count / 8) as usize;
    let row_bytes = width as usize * bytes_per_pixel;
    let stride = row_bytes.div_ceil(4) * 4;
    let pixel_bytes = stride
        .checked_mul(height as usize)
        .ok_or(ClipboardError::InvalidData("DIB dimensions overflow"))?;
    let mut offset = header.size as usize;
    if header.compression == BI_BITFIELDS {
        // Where each colour sits, which Windows adds to a Print Screen. After
        // the short header or inside a longer one, the place is the same.
        let masks = bytes.get(header_size..header_size + 12);
        let usual = [0, 0, 0xFF, 0, 0, 0xFF, 0, 0, 0xFF, 0, 0, 0];
        if header.bit_count != 32 || masks != Some(&usual[..]) {
            return Err(ClipboardError::InvalidData("unsupported DIB colour masks"));
        }
        offset = offset.max(header_size + 12);
    }
    if bytes.len() < offset.saturating_add(pixel_bytes) {
        return Err(ClipboardError::InvalidData("DIB pixels are truncated"));
    }
    let mut rgba = vec![0_u8; width as usize * height as usize * 4];
    for y in 0..height as usize {
        let source_y = if header.height > 0 {
            height as usize - 1 - y
        } else {
            y
        };
        let source = &bytes[offset + source_y * stride..offset + source_y * stride + row_bytes];
        let target = &mut rgba[y * width as usize * 4..(y + 1) * width as usize * 4];
        for x in 0..width as usize {
            let source = &source[x * bytes_per_pixel..x * bytes_per_pixel + bytes_per_pixel];
            let target = &mut target[x * 4..x * 4 + 4];
            target[0] = source[2];
            target[1] = source[1];
            target[2] = source[0];
            target[3] = if bytes_per_pixel == 4 { source[3] } else { 255 };
        }
    }
    // Many apps leave the fourth byte empty, which would make it invisible.
    if rgba.chunks_exact(4).all(|pixel| pixel[3] == 0) {
        rgba.chunks_exact_mut(4).for_each(|pixel| pixel[3] = 255);
    }
    Ok(ClipboardContent::image(width, height, &rgba)?)
}

fn build_file_list(paths: &[String]) -> Result<Vec<u8>, ClipboardError> {
    let header = DropFiles {
        files: std::mem::size_of::<DropFiles>() as u32,
        x: 0,
        y: 0,
        non_client: 0,
        wide: 1,
    };
    let mut bytes = unsafe {
        std::slice::from_raw_parts(
            (&header as *const DropFiles).cast::<u8>(),
            std::mem::size_of::<DropFiles>(),
        )
    }
    .to_vec();
    let mut wide = Vec::new();
    for path in paths {
        if path.contains('\0') {
            return Err(ClipboardError::InvalidData(
                "file path contains a null character",
            ));
        }
        wide.extend(path.encode_utf16());
        wide.push(0);
    }
    wide.push(0);
    bytes.extend(wide_bytes(&wide));
    Ok(bytes)
}

fn build_dib(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, ClipboardError> {
    let row_bytes = width as usize * 4;
    let image_bytes = row_bytes
        .checked_mul(height as usize)
        .ok_or(ClipboardError::InvalidData("image dimensions overflow"))?;
    let header = BitmapInfoHeader {
        size: std::mem::size_of::<BitmapInfoHeader>() as u32,
        width: width as i32,
        height: height as i32,
        planes: 1,
        bit_count: 32,
        compression: BI_RGB,
        size_image: image_bytes as u32,
        x_pixels_per_meter: 0,
        y_pixels_per_meter: 0,
        colors_used: 0,
        important_colors: 0,
    };
    let mut bytes = unsafe {
        std::slice::from_raw_parts(
            (&header as *const BitmapInfoHeader).cast::<u8>(),
            std::mem::size_of::<BitmapInfoHeader>(),
        )
    }
    .to_vec();
    bytes.reserve(image_bytes);
    for y in (0..height as usize).rev() {
        for x in 0..width as usize {
            let index = (y * width as usize + x) * 4;
            bytes.extend_from_slice(&[
                rgba[index + 2],
                rgba[index + 1],
                rgba[index],
                rgba[index + 3],
            ]);
        }
    }
    Ok(bytes)
}

fn set_global_bytes(format: u32, bytes: &[u8]) -> Result<(), ClipboardError> {
    let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len()) };
    if memory.is_null() {
        return Err(last_error("allocate"));
    }
    let mut allocation = GlobalAllocation {
        memory,
        armed: true,
    };
    {
        let pointer = unsafe { GlobalLock(memory) };
        if pointer.is_null() {
            return Err(last_error("lock"));
        }
        let _lock = GlobalLockGuard(memory);
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer.cast::<u8>(), bytes.len());
        }
    }
    if unsafe { SetClipboardData(format, memory) }.is_null() {
        return Err(last_error("set"));
    }
    allocation.armed = false;
    Ok(())
}

unsafe fn clipboard_owner_path() -> Option<String> {
    let window = unsafe { GetClipboardOwner() };
    if window.is_null() {
        return None;
    }
    let mut process_id = 0_u32;
    if unsafe { GetWindowThreadProcessId(window, &mut process_id) } == 0 || process_id == 0 {
        return None;
    }
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id) };
    if process.is_null() {
        return None;
    }
    let _process = ProcessHandle(process);
    let mut buffer = [0_u16; 32_768];
    let mut length = buffer.len() as u32;
    if unsafe { QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut length) } == 0 {
        return None;
    }
    String::from_utf16(&buffer[..length as usize]).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_print_screen_picture_is_read_and_can_be_seen() {
        // 40-byte header, 1 by 1, 32 bits, BI_BITFIELDS, then the three masks.
        let mut dib = Vec::new();
        for field in [40u32, 1, 1, 1 | 32 << 16, BI_BITFIELDS, 4, 0, 0, 0, 0] {
            dib.extend(field.to_le_bytes());
        }
        for mask in [0x00FF_0000u32, 0x0000_FF00, 0x0000_00FF] {
            dib.extend(mask.to_le_bytes());
        }
        dib.extend([3, 2, 1, 0]);
        let content = parse_dib(&dib).unwrap();
        let ClipboardContent::Image(image) = &content else {
            panic!("not a picture");
        };
        assert_eq!(image.decoded_rgba().unwrap(), [1, 2, 3, 255]);
        dib[40] = 9;
        assert!(parse_dib(&dib).is_err());
    }
}
