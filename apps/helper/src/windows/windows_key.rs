//! The Windows key alone opens Search or Launcher instead of Start.
//!
//! Windows shows every key to this program first, on a thread that does
//! nothing else. Nothing is kept, and nothing goes into another program. When
//! the Windows key comes up alone, one more key is pressed just before that. So
//! Windows sees a shortcut and leaves Start closed, and Helper, which has that
//! shortcut, may bring a window to the front.

use super::screen_is_taken;
use helper_core::WindowsKey;
use session_core::gaming;
use std::cell::{Cell, RefCell};
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::sync::mpsc::channel;
use std::thread::JoinHandle;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as keys;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

/// Keys that no keyboard has. Windows 11 uses Win+F24 itself.
const SIGNALS: [u16; 2] = [0xE8, 0x97];

/// Marks the keys that this file presses.
const OURS: usize = 0x4C59_4645;

thread_local! {
    static KEY: RefCell<WindowsKey> = RefCell::default();
    static SIGNAL: Cell<u16> = const { Cell::new(0) };
}

pub struct Hook {
    window: HWND,
    id: i32,
    thread: u32,
    join: Option<JoinHandle<()>>,
}

impl Hook {
    /// `window` gets `WM_HOTKEY` with `id`. `None` when Windows refuses.
    pub fn start(window: HWND, id: i32) -> Option<Self> {
        let modifiers = keys::MOD_WIN | keys::MOD_NOREPEAT;
        let signal = SIGNALS.into_iter().find(|key| unsafe {
            keys::RegisterHotKey(window, id, modifiers, u32::from(*key)) != 0
        })?;
        let mut hook = Self {
            window,
            id,
            thread: 0,
            join: None,
        };
        let (ready, answer) = channel();
        let listen = move || unsafe {
            SIGNAL.set(signal);
            let mut message = ui::MSG::default();
            // Makes the queue that the end is posted to.
            ui::PeekMessageW(&mut message, null_mut(), 0, 0, ui::PM_NOREMOVE);
            let module = GetModuleHandleW(null());
            let hook = ui::SetWindowsHookExW(ui::WH_KEYBOARD_LL, Some(heard), module, 0);
            let thread = (!hook.is_null()).then(|| GetCurrentThreadId());
            if ready.send(thread).is_err() || hook.is_null() {
                return;
            }
            while ui::GetMessageW(&mut message, null_mut(), 0, 0) > 0 {}
            ui::UnhookWindowsHookEx(hook);
        };
        let thread = std::thread::Builder::new().name("windows-key".into());
        hook.join = thread.spawn(listen).ok();
        hook.thread = answer.recv().ok()??;
        Some(hook)
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        unsafe {
            if self.thread != 0 {
                ui::PostThreadMessageW(self.thread, ui::WM_QUIT, 0, 0);
            }
            keys::UnregisterHotKey(self.window, self.id);
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

unsafe extern "system" fn heard(code: i32, wparam: usize, lparam: isize) -> isize {
    if code == ui::HC_ACTION as i32 {
        let event = &*(lparam as *const ui::KBDLLHOOKSTRUCT);
        if event.dwExtraInfo != OURS {
            let down = event.flags & ui::LLKHF_UP == 0;
            let alone = KEY.with_borrow_mut(|key| key.hear(event.vkCode, down, others_held()));
            // Session tells when a game runs. Without it, a full screen counts.
            let playing = || gaming().is_none() && screen_is_taken();
            if alone && !playing() && press_instead(event.vkCode as u16) {
                return 1;
            }
        }
    }
    ui::CallNextHookEx(null_mut(), code, wparam, lparam)
}

fn others_held() -> bool {
    [keys::VK_CONTROL, keys::VK_MENU, keys::VK_SHIFT]
        .iter()
        .any(|key| unsafe { keys::GetAsyncKeyState(i32::from(*key)) } < 0)
}

/// The signal, and then the Windows key coming up. Unless all of it went out, the
/// real key has to come up by itself, or it would stay down.
fn press_instead(windows: u16) -> bool {
    let key = |key, flags| keys::INPUT {
        r#type: keys::INPUT_KEYBOARD,
        Anonymous: keys::INPUT_0 {
            ki: keys::KEYBDINPUT {
                wVk: key,
                dwFlags: flags,
                dwExtraInfo: OURS,
                ..Default::default()
            },
        },
    };
    let up = keys::KEYEVENTF_KEYUP;
    let inputs = [
        key(SIGNAL.get(), 0),
        key(SIGNAL.get(), up),
        key(windows, up | keys::KEYEVENTF_EXTENDEDKEY),
    ];
    let size = size_of::<keys::INPUT>() as i32;
    unsafe { keys::SendInput(inputs.len() as u32, inputs.as_ptr(), size) == inputs.len() as u32 }
}
