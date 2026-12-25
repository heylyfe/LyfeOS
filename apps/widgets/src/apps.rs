//! The apps on the bar: which windows are open, their icons, and what a click
//! does. Only documented calls; nothing goes inside another program.

use crate::draw::bar::{logo, Icon};
use crate::windows::{open_app, open_outside};
use design_tokens::ui::win32::canvas::Canvas;
use design_tokens::ui::win32::wide;
use design_tokens::ui::{IconKind, UiTheme};
use design_tokens::Rgb;
use std::collections::HashMap;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::mpsc::{channel, Sender};
use widgets_core::bar::{App, Open};
use windows::core::HSTRING;
use windows::Win32::Foundation::SIZE;
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY,
};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::System::Com as com;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as input;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;
use workspaces_core::{Desktop, WindowsDesktop};

/// Where Setup puts our apps.
pub fn root() -> PathBuf {
    let folder = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    folder.unwrap_or_default().join(r"Programs\LyfeOS")
}

/// The windows a taskbar shows, and whether the one in front fills the main
/// screen, where the point 0, 0 always is.
pub fn open_windows(front: isize) -> (Vec<Open>, bool) {
    let root = root();
    let root = root.to_string_lossy();
    let windows = WindowsDesktop::new().windows().unwrap_or_default();
    let mut open = Vec::new();
    let mut fills = false;
    for window in windows {
        // The desktop itself.
        if ["Progman", "WorkerW"].contains(&window.class.as_str()) {
            continue;
        }
        let number = window.id.0 as isize;
        fills |= number == front && window.fullscreen && {
            let frame = window.frame;
            (frame.left..frame.right).contains(&0) && (frame.top..frame.bottom).contains(&0)
        };
        if window.title.is_empty() {
            continue;
        }
        let app = App::of(&window.exe, window.app_id.as_deref(), &window.class, &root);
        open.extend(app.map(|app| Open {
            window: number,
            app,
            title: window.title,
        }));
    }
    (open, fills)
}

/// The icons, found by a thread: a file on a slow drive can take a while.
pub struct Icons {
    known: HashMap<App, Option<Icon>>,
    ask: Sender<(App, [i32; 2])>,
}

pub type Found = (App, Icon);

impl Icons {
    /// `message` brings a boxed [`Found`] in its `lparam`.
    pub fn new(hwnd: HWND, message: u32) -> Self {
        let (ask, asked) = channel::<(App, [i32; 2])>();
        let hwnd = hwnd as isize;
        std::thread::spawn(move || unsafe {
            com::CoInitializeEx(null_mut(), com::COINIT_APARTMENTTHREADED as u32);
            while let Ok((app, sides)) = asked.recv() {
                let [small, large] = sides.map(|side| (picture(&app, side), side));
                let found: Found = (app, Icon { small, large });
                let found = Box::into_raw(Box::new(found));
                if ui::PostMessageW(hwnd as HWND, message, 0, found as isize) == 0 {
                    drop(Box::from_raw(found));
                }
            }
            com::CoUninitialize();
        });
        Self {
            known: HashMap::new(),
            ask,
        }
    }

    /// Asks for the icon of an app that is new here.
    pub fn want(&mut self, app: &App, sides: [i32; 2]) {
        if !self.known.contains_key(app) {
            self.known.insert(app.clone(), None);
            let _ = self.ask.send((app.clone(), sides));
        }
    }

    pub fn take(&mut self, (app, icon): Found) {
        self.known.insert(app, Some(icon));
    }

    pub fn get(&self, app: &App) -> Option<&Icon> {
        self.known.get(app)?.as_ref()
    }

    /// For another scale, all of them are drawn again.
    pub fn forget(&mut self) {
        self.known.clear();
    }
}

fn picture(app: &App, side: i32) -> Vec<u32> {
    let found = match app {
        App::Ours(id) => Some(logo(IconKind::for_app(id), side)),
        App::Store(id) => store_icon(id, side),
        App::File(exe) => file_icon(exe, side),
    };
    found.unwrap_or_else(|| logo(IconKind::App, side))
}

fn file_icon(exe: &str, side: i32) -> Option<Vec<u32>> {
    let exe = wide(exe);
    let mut icon = null_mut();
    unsafe {
        // It takes a path of exactly this many letters.
        let mut path = [0u16; 260];
        path.get_mut(..exe.len())?.copy_from_slice(&exe);
        ui::PrivateExtractIconsW(path.as_ptr(), 0, side, side, &mut icon, null_mut(), 1, 0);
        if icon.is_null() {
            return None;
        }
    }
    let on = |behind: Rgb| {
        let mut canvas = Canvas::new(side, side, UiTheme::dark(), 96)?;
        canvas.fill(canvas.all, behind);
        canvas.icon(icon, canvas.all);
        Some(canvas.pixels().to_vec())
    };
    let level = |level| Rgb {
        r: level,
        g: level,
        b: level,
    };
    let both = on(level(0)).zip(on(level(255)));
    unsafe { ui::DestroyIcon(icon) };
    let (dark, light) = both?;
    // What differs between the two is see-through.
    let pixel = |(dark, light): (u32, u32)| {
        let ([b, g, r, _], [_, light, ..]) = (dark.to_le_bytes(), light.to_le_bytes());
        let alpha = 255 - light.saturating_sub(g);
        u32::from_le_bytes([b.min(alpha), g.min(alpha), r.min(alpha), alpha])
    };
    Some(dark.into_iter().zip(light).map(pixel).collect())
}

fn store_icon(id: &str, side: i32) -> Option<Vec<u32>> {
    let name = HSTRING::from(format!(r"shell:AppsFolder\{id}"));
    let mut pixels = vec![0u32; (side * side) as usize];
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&name, None).ok()?;
        let bitmap = item
            .GetImage(SIZE { cx: side, cy: side }, SIIGBF_ICONONLY)
            .ok()?;
        let mut info = gdi::BITMAPINFO {
            bmiHeader: gdi::BITMAPINFOHEADER {
                biSize: size_of::<gdi::BITMAPINFOHEADER>() as u32,
                biWidth: side,
                biHeight: -side,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let hdc = gdi::GetDC(null_mut());
        let (rows, to) = (side as u32, pixels.as_mut_ptr().cast());
        let read = gdi::GetDIBits(hdc, bitmap.0, 0, rows, to, &mut info, gdi::DIB_RGB_COLORS);
        gdi::ReleaseDC(null_mut(), hdc);
        gdi::DeleteObject(bitmap.0);
        (read == side).then_some(pixels)
    }
}

pub fn start(app: &App) {
    match app {
        App::Ours(id) => open_app(id, &app.name()),
        App::Store(id) => open_outside(&format!(r"shell:AppsFolder\{id}")),
        App::File(exe) => open_outside(exe),
    }
}

pub fn show(window: isize) {
    let hwnd = window as HWND;
    unsafe {
        if ui::IsIconic(hwnd) != 0 {
            // Not waited for: the program may hang.
            ui::ShowWindowAsync(hwnd, ui::SW_RESTORE);
        }
        ui::SetForegroundWindow(hwnd);
    }
}

pub fn minimise(window: isize) {
    unsafe { ui::ShowWindowAsync(window as HWND, ui::SW_MINIMIZE) };
}

/// As its own X does, so it can still ask to save.
pub fn close(window: isize) {
    let close = ui::SC_CLOSE as usize;
    unsafe { ui::PostMessageW(window as HWND, ui::WM_SYSCOMMAND, close, 0) };
}

/// Presses the Windows key, with a letter or alone.
pub fn windows_key(letter: Option<u8>) {
    let key = |key: u16, up: bool| input::INPUT {
        r#type: input::INPUT_KEYBOARD,
        Anonymous: input::INPUT_0 {
            ki: input::KEYBDINPUT {
                wVk: key,
                dwFlags: if up { input::KEYEVENTF_KEYUP } else { 0 },
                ..Default::default()
            },
        },
    };
    let letter = letter.map(u16::from);
    let mut keys = vec![key(input::VK_LWIN, false)];
    keys.extend(letter.map(|letter| key(letter, false)));
    keys.extend(letter.map(|letter| key(letter, true)));
    keys.push(key(input::VK_LWIN, true));
    let size = size_of::<input::INPUT>() as i32;
    unsafe { input::SendInput(keys.len() as u32, keys.as_ptr(), size) };
}

/// The name of a message that every program may register.
pub fn message(name: &str) -> u32 {
    unsafe { ui::RegisterWindowMessageW(wide(name).as_ptr()) }
}
