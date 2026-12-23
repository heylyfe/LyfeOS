use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::Once;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{GetSysColorBrush, UpdateWindow, COLOR_BTNFACE};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, GetSaveFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT,
    OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

static INPUT_STATE: AtomicPtr<InputState> = AtomicPtr::new(null_mut());
static REGISTER_INPUT: Once = Once::new();
// From winuser.h; windows-sys leaves it out.
const EM_SETSEL: u32 = 0xB1;

struct InputState {
    edit: HWND,
    result: Option<String>,
}

pub(super) fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

pub(super) fn message(hwnd: HWND, text: &str, error: bool) {
    unsafe {
        MessageBoxW(
            hwnd,
            wide(text).as_ptr(),
            wide("Sketch").as_ptr(),
            if error {
                MB_ICONERROR
            } else {
                MB_ICONINFORMATION
            },
        );
    }
}

/// Yes, no, or `None` to stay.
pub(super) fn ask(hwnd: HWND, question: &str) -> Option<bool> {
    let buttons = MB_YESNOCANCEL | MB_ICONQUESTION;
    match unsafe {
        MessageBoxW(
            hwnd,
            wide(question).as_ptr(),
            wide("Sketch").as_ptr(),
            buttons,
        )
    } {
        IDYES => Some(true),
        IDNO => Some(false),
        _ => None,
    }
}

pub(super) fn file_dialog(
    hwnd: HWND,
    save: bool,
    title: &str,
    filters: &[(&str, &str)],
    extension: &str,
    initial: Option<&Path>,
) -> Option<PathBuf> {
    let mut filter = Vec::new();
    for (name, pattern) in filters {
        filter.extend(name.encode_utf16());
        filter.push(0);
        filter.extend(pattern.encode_utf16());
        filter.push(0);
    }
    filter.push(0);
    let mut file = [0u16; 32_768];
    if let Some(initial) = initial {
        let value = initial.as_os_str().to_string_lossy();
        let encoded = value.encode_utf16().collect::<Vec<_>>();
        let length = encoded.len().min(file.len() - 1);
        file[..length].copy_from_slice(&encoded[..length]);
    }
    let title = wide(title);
    let extension = wide(extension);
    unsafe {
        let mut options: OPENFILENAMEW = zeroed();
        options.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        options.hwndOwner = hwnd;
        options.lpstrFilter = filter.as_ptr();
        options.lpstrFile = file.as_mut_ptr();
        options.nMaxFile = file.len() as u32;
        options.lpstrTitle = title.as_ptr();
        options.lpstrDefExt = extension.as_ptr();
        options.Flags = OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | if save {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            };
        let accepted = if save {
            GetSaveFileNameW(&mut options)
        } else {
            GetOpenFileNameW(&mut options)
        };
        if accepted == 0 {
            return None;
        }
        let length = file
            .iter()
            .position(|value| *value == 0)
            .unwrap_or(file.len());
        Some(PathBuf::from(String::from_utf16_lossy(&file[..length])))
    }
}

pub(super) fn popup(hwnd: HWND, point: crate::Point, items: &[(&str, u32)]) -> Option<u32> {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        for (label, identifier) in items {
            AppendMenuW(menu, MF_STRING, *identifier as usize, wide(label).as_ptr());
        }
        let command = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x as i32,
            point.y as i32,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(menu);
        (command != 0).then_some(command as u32)
    }
}

pub(super) fn text_input(hwnd: HWND, title: &str, prompt: &str, current: &str) -> Option<String> {
    REGISTER_INPUT.call_once(|| unsafe {
        let instance = GetModuleHandleW(null());
        let class_name = wide("SketchInputClass");
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(input_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: null_mut(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: GetSysColorBrush(COLOR_BTNFACE),
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: null_mut(),
        };
        RegisterClassExW(&class);
    });
    unsafe {
        EnableWindow(hwnd, 0);
        let mut state = Box::new(InputState {
            edit: null_mut(),
            result: None,
        });
        INPUT_STATE.store(&mut *state, Ordering::Relaxed);
        let instance = GetModuleHandleW(null());
        let class = wide("SketchInputClass");
        let title_wide = wide(title);
        let window = CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            class.as_ptr(),
            title_wide.as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            120,
            120,
            440,
            180,
            hwnd,
            null_mut(),
            instance,
            null(),
        );
        if window.is_null() {
            EnableWindow(hwnd, 1);
            INPUT_STATE.store(null_mut(), Ordering::Relaxed);
            return None;
        }
        let prompt_wide = wide(prompt);
        CreateWindowExW(
            WS_EX_WINDOWEDGE,
            wide("STATIC").as_ptr(),
            prompt_wide.as_ptr(),
            WS_CHILD | WS_VISIBLE,
            12,
            12,
            400,
            22,
            window,
            null_mut(),
            instance,
            null(),
        );
        state.edit = CreateWindowExW(
            WS_EX_WINDOWEDGE,
            wide("EDIT").as_ptr(),
            wide(current).as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
            12,
            40,
            400,
            26,
            window,
            null_mut(),
            instance,
            null(),
        );
        for (identifier, label, x) in [(1isize, "OK", 232), (2isize, "Cancel", 322)] {
            CreateWindowExW(
                0,
                wide("BUTTON").as_ptr(),
                wide(label).as_ptr(),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | if identifier == 1 {
                        BS_DEFPUSHBUTTON
                    } else {
                        BS_PUSHBUTTON
                    } as u32,
                x,
                82,
                80,
                28,
                window,
                identifier as *mut c_void,
                instance,
                null(),
            );
        }
        SetFocus(state.edit);
        SendMessageW(state.edit, EM_SETSEL, 0, -1);
        ShowWindow(window, SW_SHOW);
        UpdateWindow(window);
        let mut message: MSG = zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            // Tab, Enter and Esc.
            if IsDialogMessageW(window, &message) != 0 {
                continue;
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        EnableWindow(hwnd, 1);
        SetForegroundWindow(hwnd);
        INPUT_STATE.store(null_mut(), Ordering::Relaxed);
        state.result.take()
    }
}

unsafe extern "system" fn input_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_COMMAND => {
            let state = INPUT_STATE.load(Ordering::Relaxed);
            if state.is_null() {
                return DefWindowProcW(hwnd, message, wparam, lparam);
            }
            match wparam as isize {
                1 => {
                    let length = GetWindowTextLengthW((*state).edit);
                    let mut buffer = vec![0u16; length as usize + 1];
                    GetWindowTextW((*state).edit, buffer.as_mut_ptr(), buffer.len() as i32);
                    let end = buffer
                        .iter()
                        .position(|value| *value == 0)
                        .unwrap_or(buffer.len());
                    (*state).result = Some(String::from_utf16_lossy(&buffer[..end]));
                    DestroyWindow(hwnd);
                    0
                }
                2 => {
                    DestroyWindow(hwnd);
                    0
                }
                _ => DefWindowProcW(hwnd, message, wparam, lparam),
            }
        }
        WM_CLOSE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
