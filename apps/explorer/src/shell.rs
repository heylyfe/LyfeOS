//! Windows shell services: the real context menu (IContextMenu, so shell
//! extensions work), verbs, "Open with", "show in Windows" and copy as text.
//! Everything here pumps messages: never call it under the App lock. The
//! calling thread must be a COM single-threaded apartment.
use crate::win32::*;
use std::cell::Cell;
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

type Ptr = *mut c_void;

const fn iid(a: u32) -> [u8; 16] {
    let a = a.to_le_bytes();
    [
        a[0], a[1], a[2], a[3], 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46,
    ]
}
const IID_SHELL_FOLDER: [u8; 16] = iid(0x000214E6);
const IID_CONTEXT_MENU: [u8; 16] = iid(0x000214E4);
const IID_CONTEXT_MENU2: [u8; 16] = iid(0x000214F4);
const IID_CONTEXT_MENU3: [u8; 16] = [
    0xA0, 0xE0, 0xFC, 0xBC, 0x17, 0xEC, 0xD0, 0x11, 0x8D, 0x10, 0x00, 0xA0, 0xC9, 0x0F, 0x27, 0x19,
];

/// An owned COM reference.
struct Com(Ptr);
impl Com {
    /// # Safety
    /// `index` must name a method with signature `F`.
    unsafe fn method<F: Copy>(&self, index: usize) -> F {
        let table = *(self.0 as *const *const usize);
        std::mem::transmute_copy(&*table.add(index))
    }
    fn query(&self, id: &[u8; 16]) -> Option<Com> {
        type F = unsafe extern "system" fn(Ptr, *const [u8; 16], *mut Ptr) -> i32;
        let mut out = null_mut();
        let hr = unsafe { self.method::<F>(0)(self.0, id, &mut out) };
        (hr >= 0 && !out.is_null()).then(|| Com(out))
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        type F = unsafe extern "system" fn(Ptr) -> u32;
        unsafe { self.method::<F>(2)(self.0) };
    }
}

struct Pidl(Ptr);
impl Pidl {
    fn parse(path: &Path) -> Option<Pidl> {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let mut out = null_mut();
        let hr = unsafe { SHParseDisplayName(wide.as_ptr(), null_mut(), &mut out, 0, null_mut()) };
        (hr >= 0 && !out.is_null()).then(|| Pidl(out))
    }
}
impl Drop for Pidl {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(self.0) };
    }
}

/// The IContextMenu for `paths` (all in one folder), or for the background of
/// `folder` when `paths` is empty.
fn context_menu(hwnd: HWND, folder: &Path, paths: &[PathBuf]) -> Option<Com> {
    type ViewObject = unsafe extern "system" fn(Ptr, HWND, *const [u8; 16], *mut Ptr) -> i32;
    type UiObject = unsafe extern "system" fn(
        Ptr,
        HWND,
        u32,
        *const Ptr,
        *const [u8; 16],
        *mut u32,
        *mut Ptr,
    ) -> i32;
    let mut out = null_mut();
    if paths.is_empty() {
        let pidl = Pidl::parse(folder)?;
        let mut sf = null_mut();
        if unsafe { SHBindToObject(null_mut(), pidl.0, null_mut(), &IID_SHELL_FOLDER, &mut sf) } < 0
            || sf.is_null()
        {
            return None;
        }
        let sf = Com(sf);
        let hr = unsafe { sf.method::<ViewObject>(8)(sf.0, hwnd, &IID_CONTEXT_MENU, &mut out) };
        return (hr >= 0 && !out.is_null()).then(|| Com(out));
    }
    let pidls: Vec<Pidl> = paths.iter().filter_map(|p| Pidl::parse(p)).collect();
    if pidls.len() != paths.len() {
        return None;
    }
    let mut parent: Option<Com> = None;
    let mut children: Vec<Ptr> = Vec::with_capacity(pidls.len());
    for p in &pidls {
        let (mut sf, mut child) = (null_mut(), null_mut::<c_void>());
        if unsafe { SHBindToParent(p.0, &IID_SHELL_FOLDER, &mut sf, &mut child) } < 0 {
            return None;
        }
        // `child` points into `p`, which outlives the call below.
        children.push(child);
        let sf = Com(sf);
        parent.get_or_insert(sf);
    }
    let sf = parent?;
    let hr = unsafe {
        sf.method::<UiObject>(10)(
            sf.0,
            hwnd,
            children.len() as u32,
            children.as_ptr(),
            &IID_CONTEXT_MENU,
            null_mut(),
            &mut out,
        )
    };
    (hr >= 0 && !out.is_null()).then(|| Com(out))
}

thread_local! {
    /// The open shell menu's IContextMenu2 / 3, so submenus such as "Send to"
    /// can fill and draw themselves.
    static MENU2: Cell<Ptr> = const { Cell::new(null_mut()) };
    static MENU3: Cell<Ptr> = const { Cell::new(null_mut()) };
}

/// Call from the owner's window procedure. `Some` when the shell menu handled
/// the message.
pub fn menu_message(msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    // WM_INITMENUPOPUP, WM_DRAWITEM, WM_MEASUREITEM, WM_MENUCHAR
    if !matches!(msg, 0x0117 | 0x002B | 0x002C | 0x0120) {
        return None;
    }
    type Msg2 = unsafe extern "system" fn(Ptr, u32, WPARAM, LPARAM) -> i32;
    type Msg3 = unsafe extern "system" fn(Ptr, u32, WPARAM, LPARAM, *mut LRESULT) -> i32;
    let three = MENU3.get();
    if !three.is_null() {
        let com = std::mem::ManuallyDrop::new(Com(three));
        let mut result = 0;
        let hr = unsafe { com.method::<Msg3>(7)(three, msg, wp, lp, &mut result) };
        return (hr >= 0).then_some(result);
    }
    let two = MENU2.get();
    if !two.is_null() && msg != 0x0120 {
        let com = std::mem::ManuallyDrop::new(Com(two));
        let hr = unsafe { com.method::<Msg2>(6)(two, msg, wp, lp) };
        return (hr >= 0).then_some(isize::from(msg != 0x0117));
    }
    None
}

#[repr(C)]
struct InvokeInfo {
    size: u32,
    mask: u32,
    hwnd: HWND,
    verb: *const u8,
    parameters: *const u8,
    directory: *const u8,
    show: i32,
    hotkey: u32,
    icon: isize,
    title: *const u8,
    verb_w: *const u16,
    parameters_w: *const u16,
    directory_w: *const u16,
    title_w: *const u16,
    at: POINT,
}

fn invoke(cm: &Com, hwnd: HWND, verb: *const u8, verb_w: *const u16, at: POINT) -> bool {
    type F = unsafe extern "system" fn(Ptr, *const InvokeInfo) -> i32;
    let mut flags = 0x4000 | 0x2000_0000; // UNICODE | PTINVOKE
    if unsafe { GetKeyState(VK_SHIFT as i32) } < 0 {
        flags |= 0x1000_0000; // CMIC_MASK_SHIFT_DOWN
    }
    if unsafe { GetKeyState(VK_CONTROL as i32) } < 0 {
        flags |= 0x4000_0000; // CMIC_MASK_CONTROL_DOWN
    }
    let info = InvokeInfo {
        size: std::mem::size_of::<InvokeInfo>() as u32,
        mask: flags,
        hwnd,
        verb,
        parameters: null(),
        directory: null(),
        show: SW_SHOWNORMAL,
        hotkey: 0,
        icon: 0,
        title: null(),
        verb_w,
        parameters_w: null(),
        directory_w: null(),
        title_w: null(),
        at,
    };
    unsafe { cm.method::<F>(4)(cm.0, &info) >= 0 }
}

/// Runs a canonical verb ("properties") on the selection, or on the folder
/// itself when nothing is selected.
pub fn invoke_verb(hwnd: HWND, folder: &Path, paths: &[PathBuf], verb: &str) -> bool {
    let own;
    let (dir, paths) = if paths.is_empty() {
        own = [folder.to_path_buf()];
        (folder.parent().unwrap_or(folder), &own[..])
    } else {
        (folder, paths)
    };
    // Drive roots have no parent item: use the shell's own entry point.
    if paths.len() == 1 && paths[0].parent().is_none() {
        return execute_verb(hwnd, &paths[0], verb);
    }
    let Some(cm) = context_menu(hwnd, dir, paths) else {
        return false;
    };
    // Some verbs only exist after the menu has been populated.
    let menu = unsafe { CreatePopupMenu() };
    let ok = query(&cm, menu, 0);
    let mut a = verb.as_bytes().to_vec();
    a.push(0);
    let w = wide(verb);
    let done = ok && invoke(&cm, hwnd, a.as_ptr(), w.as_ptr(), POINT::default());
    unsafe { DestroyMenu(menu) };
    done
}

fn execute_verb(hwnd: HWND, path: &Path, verb: &str) -> bool {
    let file: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let verb = wide(verb);
    let mut info: ShellExecuteInfo = unsafe { std::mem::zeroed() };
    info.size = std::mem::size_of::<ShellExecuteInfo>() as u32;
    info.mask = 0x0C; // SEE_MASK_INVOKEIDLIST
    info.hwnd = hwnd;
    info.verb = verb.as_ptr();
    info.file = file.as_ptr();
    info.show = SW_SHOWNORMAL;
    unsafe { ShellExecuteExW(&mut info) != 0 }
}

const FIRST: u32 = 1;
const LAST: u32 = 0x7FFF;

fn query(cm: &Com, menu: HMENU, flags: u32) -> bool {
    type F = unsafe extern "system" fn(Ptr, HMENU, u32, u32, u32, u32) -> i32;
    unsafe { cm.method::<F>(3)(cm.0, menu, 0, FIRST, LAST, flags) >= 0 }
}

/// The verb behind a chosen command, lower case; empty when the handler has
/// none.
fn verb_of(cm: &Com, id: u32) -> String {
    type F = unsafe extern "system" fn(Ptr, usize, u32, *mut u32, *mut u16, u32) -> i32;
    let mut buf = [0u16; 128];
    // GCS_VERBW
    let hr = unsafe {
        cm.method::<F>(5)(
            cm.0,
            (id - FIRST) as usize,
            4,
            null_mut(),
            buf.as_mut_ptr(),
            buf.len() as u32,
        )
    };
    if hr < 0 {
        return String::new();
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
    String::from_utf16_lossy(&buf[..n]).to_lowercase()
}

/// Shows the classic Windows menu at `at` and runs the choice. Returns the
/// chosen verb ("" when it has none) or `None` when dismissed.
pub fn show_shell_menu(
    hwnd: HWND,
    folder: &Path,
    paths: &[PathBuf],
    at: POINT,
    extended: bool,
) -> Option<String> {
    let cm = context_menu(hwnd, folder, paths)?;
    let menu = unsafe { CreatePopupMenu() };
    let flags = if extended { 0x100 } else { 0 }; // CMF_EXTENDEDVERBS
    let mut chosen = None;
    if query(&cm, menu, flags) {
        let three = cm.query(&IID_CONTEXT_MENU3);
        let two = cm.query(&IID_CONTEXT_MENU2);
        MENU3.set(three.as_ref().map_or(null_mut(), |c| c.0));
        MENU2.set(two.as_ref().map_or(null_mut(), |c| c.0));
        let id = unsafe {
            SetForegroundWindow(hwnd);
            // TPM_RETURNCMD | TPM_RIGHTBUTTON
            TrackPopupMenu(menu, 0x0102, at.x, at.y, 0, hwnd, null())
        };
        MENU3.set(null_mut());
        MENU2.set(null_mut());
        if id > 0 {
            let id = id as u32;
            let verb = verb_of(&cm, id);
            let offset = (id - FIRST) as usize;
            invoke(&cm, hwnd, offset as *const u8, offset as *const u16, at);
            chosen = Some(verb);
        }
    }
    unsafe {
        DestroyMenu(menu);
        PostMessageW(hwnd, 0, 0, 0);
    }
    chosen
}

pub fn open_with(hwnd: HWND, path: &Path) {
    let file: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    #[repr(C)]
    struct OpenAs {
        file: *const u16,
        class: *const u16,
        flags: u32,
    }
    // OAIF_ALLOW_REGISTRATION | OAIF_EXEC
    let info = OpenAs {
        file: file.as_ptr(),
        class: null(),
        flags: 5,
    };
    unsafe { SHOpenWithDialog(hwnd, (&info as *const OpenAs).cast()) };
}

/// Opens Windows File Explorer with the item selected.
pub fn show_in_windows(path: &Path) {
    if let Some(p) = Pidl::parse(path) {
        unsafe { SHOpenFolderAndSelectItems(p.0, 0, null(), 0) };
    }
}

pub fn open_recycle_bin(hwnd: HWND) {
    let verb = wide("open");
    let file = wide("shell:RecycleBinFolder");
    unsafe {
        ShellExecuteW(
            hwnd,
            verb.as_ptr(),
            file.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
}

/// Quoted paths, one per line, as Windows' "Copy as path".
pub fn path_text(paths: &[PathBuf]) -> String {
    paths
        .iter()
        .map(|p| format!("\"{}\"", p.display()))
        .collect::<Vec<_>>()
        .join("\r\n")
}

pub fn copy_text(hwnd: HWND, text: &str) -> bool {
    let data = wide(text);
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return false;
        }
        EmptyClipboard();
        let h = GlobalAlloc(0x2, data.len() * 2); // GMEM_MOVEABLE
        let p = GlobalLock(h) as *mut u16;
        let mut ok = false;
        if !p.is_null() {
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            GlobalUnlock(h);
            ok = SetClipboardData(13, h) != 0; // CF_UNICODETEXT
        }
        CloseClipboard();
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds the real shell menu for temp items without showing it.
    #[test]
    fn shell_menu_is_populated_for_files_folders_and_background() {
        unsafe { CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED) };
        let dir = std::env::temp_dir().join(format!("explorer-shellmenu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.txt"), b"a").unwrap();
        std::fs::write(dir.join("b.txt"), b"b").unwrap();
        for paths in [
            vec![dir.join("a.txt")],
            vec![dir.join("a.txt"), dir.join("b.txt")],
            vec![dir.join("sub")],
            vec![],
        ] {
            let cm = context_menu(0, &dir, &paths).expect("context menu");
            let menu = unsafe { CreatePopupMenu() };
            assert!(query(&cm, menu, 0), "{paths:?}");
            assert!(unsafe { GetMenuItemCount(menu) } > 1, "{paths:?}");
            unsafe { DestroyMenu(menu) };
        }
        let _ = std::fs::remove_dir_all(&dir);
        unsafe { CoUninitialize() };
    }

    #[test]
    fn copy_as_path_quotes_each_line() {
        let p = [PathBuf::from(r"C:\a b\c.txt"), PathBuf::from(r"D:\d")];
        assert_eq!(path_text(&p), "\"C:\\a b\\c.txt\"\r\n\"D:\\d\"");
    }
}
