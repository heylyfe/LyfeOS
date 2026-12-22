#![allow(unsafe_code)]

use crate::desktop::{Desktop, OpenWindow, SoundApp, WindowAction};
use audio_core::{ApplicationVolume, AudioBackend, WindowsAudioBackend};
use std::path::Path;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows_sys::Win32::System::Threading as threading;
use windows_sys::Win32::UI::WindowsAndMessaging as ui;

#[derive(Default)]
pub struct WindowsDesktop {
    audio: Option<WindowsAudioBackend>,
}

impl WindowsDesktop {
    /// Every sound stream on every connected output: an app may not use the default one.
    fn streams(&mut self) -> Result<Vec<(String, ApplicationVolume)>, String> {
        let audio = match &mut self.audio {
            Some(audio) => audio,
            empty => empty.insert(WindowsAudioBackend::new().map_err(|error| error.to_string())?),
        };
        let outputs = audio.output_devices().map_err(|error| error.to_string())?;
        let mut streams = Vec::new();
        for device in outputs
            .devices
            .iter()
            .filter(|device| device.state.is_active())
        {
            // A device unplugged just now must not hide the others.
            for stream in audio.applications(&device.id).unwrap_or_default() {
                let name = match stream.id.process_id() {
                    0 => "System sounds".to_string(),
                    process => app_name(process).unwrap_or_else(|| stream.display_name.clone()),
                };
                streams.push((name, stream));
            }
        }
        Ok(streams)
    }
}

impl Desktop for WindowsDesktop {
    fn windows(&mut self) -> Vec<OpenWindow> {
        let mut windows = Vec::new();
        unsafe {
            ui::EnumWindows(Some(collect), &mut windows as *mut _ as LPARAM);
        }
        windows
    }

    fn sounds(&mut self) -> Result<Vec<SoundApp>, String> {
        let mut apps: Vec<SoundApp> = Vec::new();
        for (app, stream) in self.streams()? {
            match apps.iter_mut().find(|known| known.app == app) {
                Some(known) => known.muted &= stream.muted,
                None => apps.push(SoundApp {
                    app,
                    muted: stream.muted,
                }),
            }
        }
        Ok(apps)
    }

    fn act(&mut self, window: isize, action: WindowAction) -> Result<(), String> {
        let hwnd = window as HWND;
        unsafe {
            if ui::IsWindow(hwnd) == 0 {
                return Err("That window is already closed.".to_string());
            }
            let done = match action {
                WindowAction::Switch => {
                    if ui::IsIconic(hwnd) != 0 {
                        ui::ShowWindowAsync(hwnd, ui::SW_RESTORE);
                    }
                    ui::SetForegroundWindow(hwnd)
                }
                // Posted, so a window that does not answer cannot freeze Launcher.
                WindowAction::Minimize => {
                    ui::PostMessageW(hwnd, ui::WM_SYSCOMMAND, ui::SC_MINIMIZE as usize, 0)
                }
                WindowAction::Close => {
                    ui::PostMessageW(hwnd, ui::WM_SYSCOMMAND, ui::SC_CLOSE as usize, 0)
                }
            };
            if done == 0 {
                return Err(
                    "Windows did not allow it. The app may be running as administrator."
                        .to_string(),
                );
            }
        }
        Ok(())
    }

    fn mute(&mut self, app: &str, muted: bool) -> Result<(), String> {
        let streams = self.streams()?;
        let mut found = false;
        for (_, stream) in streams.iter().filter(|(name, _)| name == app) {
            let audio = self.audio.as_ref().expect("streams opened the backend");
            audio
                .set_application_mute(&stream.id, muted)
                .map_err(|error| error.to_string())?;
            found = true;
        }
        if found {
            Ok(())
        } else {
            Err(format!("{app} no longer has any sound."))
        }
    }
}

/// Keeps what Alt+Tab would show. Windows on another virtual desktop are left out.
unsafe extern "system" fn collect(hwnd: HWND, windows: LPARAM) -> i32 {
    let windows = &mut *(windows as *mut Vec<OpenWindow>);
    let mut cloaked = 0_u32;
    DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED as u32,
        &mut cloaked as *mut u32 as *mut _,
        4,
    );
    let mut process = 0;
    ui::GetWindowThreadProcessId(hwnd, &mut process);
    if cloaked != 0
        || ui::IsWindowVisible(hwnd) == 0
        || !ui::GetWindow(hwnd, ui::GW_OWNER).is_null()
        || ui::GetWindowLongPtrW(hwnd, ui::GWL_EXSTYLE) as u32 & ui::WS_EX_TOOLWINDOW != 0
        || process == threading::GetCurrentProcessId()
    {
        return 1;
    }
    let mut title = [0_u16; 512];
    let length = ui::GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32);
    let title = String::from_utf16_lossy(&title[..length.max(0) as usize]);
    if title.trim().is_empty() || title == "Program Manager" {
        return 1;
    }
    windows.push(OpenWindow {
        id: hwnd as isize,
        title,
        app: app_name(process).unwrap_or_else(|| "App".to_string()),
    });
    1
}

/// `C:\…\Discord.exe` as `Discord`.
fn app_name(process: u32) -> Option<String> {
    let mut path = [0_u16; 1024];
    let mut length = path.len() as u32;
    unsafe {
        let handle =
            threading::OpenProcess(threading::PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        if handle.is_null() {
            return None;
        }
        let read = threading::QueryFullProcessImageNameW(
            handle,
            threading::PROCESS_NAME_WIN32,
            path.as_mut_ptr(),
            &mut length,
        );
        CloseHandle(handle);
        if read == 0 {
            return None;
        }
    }
    let path = String::from_utf16_lossy(&path[..length as usize]);
    let stem = Path::new(&path).file_stem()?.to_string_lossy();
    let mut letters = stem.chars();
    let first = letters.next()?;
    Some(first.to_uppercase().chain(letters).collect())
}
