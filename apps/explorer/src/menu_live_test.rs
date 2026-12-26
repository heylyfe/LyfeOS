//! Runs the real popup on a private, never-displayed desktop, so nothing
//! appears on (or takes input from) the user's one. Ignored by default:
//! `cargo test --locked live_popup -- --ignored --nocapture`.
//! Set `LYFE_MENU_SHOTS` to a folder to keep the captured pictures.
use crate::menu::{self, navigate, Model, Nav};
use crate::theme::Theme;
use crate::win32::*;
use crate::{context_model, wide, MenuCtx};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

#[link(name = "user32")]
extern "system" {
    fn CreateDesktopW(
        n: *const u16,
        d: *const u16,
        m: *const u8,
        f: u32,
        a: u32,
        s: *const u8,
    ) -> isize;
    fn SetThreadDesktop(desk: isize) -> i32;
    fn CloseDesktop(desk: isize) -> i32;
    fn FindWindowExW(parent: HWND, after: HWND, class: *const u16, title: *const u16) -> HWND;
    fn PrintWindow(hwnd: HWND, dc: HDC, flags: u32) -> i32;
    fn PeekMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32, remove: u32) -> i32;
    fn GetWindowRect(hwnd: HWND, r: *mut RECT) -> i32;
}
#[link(name = "oleacc")]
extern "system" {
    fn AccessibleObjectFromWindow(h: HWND, id: u32, iid: *const u8, out: *mut *mut c_void) -> i32;
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Variant {
    vt: u16,
    reserved: [u16; 3],
    data: [u64; 2],
}

/// IID_IAccessible.
const IACCESSIBLE: [u8; 16] = [
    0xe0, 0x36, 0x87, 0x61, 0x3d, 0x3c, 0xcf, 0x11, 0x81, 0x0c, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71,
];

/// The accessible role a screen reader reads for `hwnd`.
unsafe fn role(hwnd: HWND) -> u64 {
    let mut acc: *mut c_void = null_mut();
    if AccessibleObjectFromWindow(hwnd, -4i32 as u32, IACCESSIBLE.as_ptr(), &mut acc) < 0 {
        return 0;
    }
    let table = *(acc as *const *const usize);
    type GetRole = unsafe extern "system" fn(*mut c_void, *const Variant, *mut Variant) -> i32;
    type Release = unsafe extern "system" fn(*mut c_void) -> u32;
    let get: GetRole = std::mem::transmute(*table.add(13));
    let release: Release = std::mem::transmute(*table.add(2));
    let child = Variant {
        vt: 3,
        ..Variant::default()
    };
    let mut out = Variant::default();
    let hr = get(acc, &child, &mut out);
    release(acc);
    if hr < 0 {
        0
    } else {
        out.data[0] & 0xffff_ffff
    }
}

fn menus() -> Vec<HWND> {
    let class = wide("ExplorerMenu");
    let mut out = Vec::new();
    let mut h = 0;
    loop {
        h = unsafe { FindWindowExW(0, h, class.as_ptr(), null()) };
        if h == 0 {
            return out;
        }
        out.push(h);
    }
}

fn wait_for(count: usize) -> Vec<HWND> {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        let found = menus();
        if found.len() == count || Instant::now() > end {
            assert_eq!(found.len(), count, "popup windows");
            std::thread::sleep(Duration::from_millis(120));
            return found;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn names_and_roles(menu: HWND) -> Vec<(String, u64)> {
    let button = wide("BUTTON");
    let mut out = Vec::new();
    let mut h = 0;
    loop {
        h = unsafe { FindWindowExW(menu, h, button.as_ptr(), null()) };
        if h == 0 {
            return out;
        }
        let mut text = [0u16; 256];
        let n = unsafe { GetWindowTextW(h, text.as_mut_ptr(), 256) };
        out.push((
            String::from_utf16_lossy(&text[..n.max(0) as usize]),
            unsafe { role(h) },
        ));
    }
}

fn capture(menu: HWND, name: &str) {
    let Some(dir) = std::env::var_os("LYFE_MENU_SHOTS").filter(|d| !d.is_empty()) else {
        return;
    };
    unsafe {
        let mut r = RECT::default();
        GetWindowRect(menu, &mut r);
        let (w, h) = (r.w(), r.h());
        let screen = GetDC(0);
        let dc = CreateCompatibleDC(screen);
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits: *mut c_void = null_mut();
        let bmp = CreateDIBSection(dc, &info, 0, &mut bits, 0, 0);
        let old = SelectObject(dc, bmp);
        let ok = PrintWindow(menu, dc, 2);
        let px = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
        let path = std::path::Path::new(&dir).join(format!("{name}.bmp"));
        crate::write_bmp(&path, w, h, px).expect("save capture");
        println!("captured {name}: {w}x{h}, PrintWindow={ok}");
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
        ReleaseDC(0, screen);
    }
}

fn press(menu: HWND, vk: usize) {
    unsafe { PostMessageW(menu, WM_KEYDOWN, vk, 0) };
    std::thread::sleep(Duration::from_millis(80));
}

/// Opens `model` on the private desktop and lets `drive` type at it.
fn run(model: Model, dpi: i32, drive: impl FnOnce() + Send + 'static) -> usize {
    let name = wide(&format!("explorer-menu-test-{}", std::process::id()));
    let desk = unsafe { CreateDesktopW(name.as_ptr(), null(), null(), 0, 0x1000_0000, null()) };
    assert_ne!(desk, 0, "private desktop");
    let ui = std::thread::spawn(move || {
        assert_ne!(unsafe { SetThreadDesktop(desk) }, 0);
        unsafe { CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED) };
        let class = wide("STATIC");
        let owner = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                null(),
                WS_POPUP | WS_VISIBLE,
                0,
                0,
                900,
                700,
                0,
                0,
                GetModuleHandleW(null()),
                null_mut(),
            )
        };
        let driver = std::thread::spawn(move || {
            assert_ne!(unsafe { SetThreadDesktop(desk) }, 0);
            unsafe { CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED) };
            drive();
        });
        let picked = menu::show(
            owner,
            model,
            POINT { x: 100, y: 100 },
            Theme::new(false, 0),
            dpi,
            true,
        );
        // Accessibility calls are served by this thread: keep pumping.
        let mut msg = MSG::default();
        while !driver.is_finished() {
            while unsafe { PeekMessageW(&mut msg, 0, 0, 0, 1) } != 0 {
                unsafe { DispatchMessageW(&msg) };
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        driver.join().expect("driver");
        unsafe { DestroyWindow(owner) };
        picked
    });
    let picked = ui.join().expect("menu thread");
    unsafe { CloseDesktop(desk) };
    picked
}

fn file_model() -> Model {
    context_model(&MenuCtx {
        has_sel: true,
        selected: vec![std::path::PathBuf::from(r"C:\x.txt")],
        ..MenuCtx::default()
    })
}

#[test]
#[ignore = "creates windows on a private desktop"]
fn live_popup_keyboard_and_accessibility() {
    // Escape dismisses; rows carry names and the menu-item role.
    let got = run(file_model(), 96, || {
        let m = wait_for(1)[0];
        let rows = names_and_roles(m);
        for (name, role) in &rows {
            println!("role {role}: {name}");
        }
        assert!(rows.len() > 8);
        assert!(rows.iter().all(|(n, r)| !n.is_empty() && *r == 12));
        capture(m, "live-open");
        press(m, VK_ESCAPE);
    });
    assert_eq!(got, 0, "Escape");

    // Arrows and Enter choose the row the model says they reach.
    let model = file_model();
    let first = navigate(&model, None, Nav::Down);
    let second = navigate(&model, first, Nav::Down);
    let third = navigate(&model, second, Nav::Down).expect("row");
    let want = model.get(third).expect("row").id;
    let got = run(model, 144, || {
        let m = wait_for(1)[0];
        press(m, VK_DOWN);
        press(m, VK_DOWN);
        capture(m, "live-focus");
        press(m, VK_RETURN);
    });
    assert_eq!(got, want, "Down, Down, Enter");

    // End, Up... into a submenu and back out with Left and Escape.
    let model = context_model(&MenuCtx::default());
    let rows = model.len();
    let sort = (0..rows)
        .find(|&i| model.get(i).is_some_and(|x| !x.submenu.is_empty()))
        .expect("submenu row");
    let mut steps = 0;
    let mut at = navigate(&model, None, Nav::Down);
    while at != Some(sort) {
        at = navigate(&model, at, Nav::Down);
        steps += 1;
        assert!(steps < rows);
    }
    let child = Model {
        actions: Vec::new(),
        items: model.get(sort).expect("sort").submenu.clone(),
    };
    let first = navigate(&child, None, Nav::Down);
    let second = navigate(&child, first, Nav::Down).expect("row");
    let want = child.get(second).expect("row").id;
    let got = run(model, 96, move || {
        let m = wait_for(1)[0];
        for _ in 0..steps {
            press(m, VK_DOWN);
        }
        press(m, VK_RIGHT);
        let both = wait_for(2);
        capture(both[0], "live-submenu");
        press(m, VK_LEFT);
        wait_for(1);
        press(m, VK_RIGHT);
        wait_for(2);
        press(m, VK_DOWN);
        press(m, VK_RETURN);
    });
    assert_eq!(got, want, "submenu choice");
}
