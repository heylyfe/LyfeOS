//! Paints the real window on a desktop of its own, which is never shown, and
//! saves what it painted as BMP files. The owner's desktop, settings, volume
//! and screens are not touched.
//!
//! `$env:RENDER_DIR = "..."; cargo test --locked render -- --ignored`

use super::*;
use audio_core::AudioError;
use windows_sys::Win32::Storage::Xps::PrintWindow;
use windows_sys::Win32::System::StationsAndDesktops as desktops;

fn pump() {
    let until = std::time::Instant::now() + std::time::Duration::from_millis(600);
    while std::time::Instant::now() < until {
        unsafe {
            let mut message = std::mem::zeroed::<ui::MSG>();
            while ui::PeekMessageW(&mut message, null_mut(), 0, 0, ui::PM_REMOVE) != 0 {
                ui::DispatchMessageW(&message);
            }
        }
    }
}

fn save(hwnd: HWND, path: &std::path::Path) {
    unsafe {
        let mut client = RECT::default();
        ui::GetClientRect(hwnd, &mut client);
        let (width, height) = (client.right, client.bottom);
        let screen = gdi::GetDC(hwnd);
        let memory = gdi::CreateCompatibleDC(screen);
        let bitmap = gdi::CreateCompatibleBitmap(screen, width, height);
        let old = gdi::SelectObject(memory, bitmap);
        if std::env::var_os("RENDER_BLT").is_some() {
            gdi::BitBlt(memory, 0, 0, width, height, screen, 0, 0, gdi::SRCCOPY);
        } else {
            // 1 is PW_CLIENTONLY.
            assert_ne!(PrintWindow(hwnd, memory, 1), 0, "PrintWindow failed");
        }
        gdi::SelectObject(memory, old);
        let mut info = gdi::BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<gdi::BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let data = pixels.as_mut_ptr().cast();
        gdi::GetDIBits(memory, bitmap, 0, height as u32, data, &mut info, 0);
        let mut file = b"BM".to_vec();
        file.extend((54 + pixels.len() as u32).to_le_bytes());
        file.extend([0; 4]);
        file.extend(54u32.to_le_bytes());
        for value in [40u32, width as u32, height as u32] {
            file.extend(value.to_le_bytes());
        }
        file.extend(1u16.to_le_bytes());
        file.extend(32u16.to_le_bytes());
        file.extend([0; 24]);
        file.extend(pixels);
        std::fs::write(path, file).unwrap();
        gdi::DeleteObject(bitmap);
        gdi::DeleteDC(memory);
        gdi::ReleaseDC(hwnd, screen);
    }
}

fn at(x: i32, y: i32) -> isize {
    ((y << 16) | (x & 0xFFFF)) as isize
}

#[test]
#[ignore = "writes pictures; run by hand"]
fn render() {
    let out = PathBuf::from(std::env::var_os("RENDER_DIR").expect("set RENDER_DIR"));
    let settings = tempfile::tempdir().unwrap();
    std::env::set_var("LOCALAPPDATA", settings.path());
    std::fs::create_dir_all(settings.path().join("LyfeOS\\Settings")).unwrap();
    set_theme(&PerUserConfigBackend::default_path().unwrap(), "light").unwrap();
    unsafe {
        let name = win32::wide("LyfeOS.RenderTest");
        // GENERIC_ALL, for a desktop that is never switched to.
        let desktop =
            desktops::CreateDesktopW(name.as_ptr(), null(), null(), 0, 0x1000_0000, null());
        assert!(!desktop.is_null());
        assert_ne!(desktops::SetThreadDesktop(desktop), 0);
        let class = AppClass::register(CLASS, IconKind::Controls, Some(window_proc)).unwrap();
        let hwnd = class.create("Control Centre", WIDTH, 660, null()).unwrap();
        pump();
        let state = &mut *(ui::GetWindowLongPtrW(hwnd, ui::GWLP_USERDATA) as *mut State);
        // From here on nothing can change the real volume.
        state.audio = Err(AudioError::Backend("render test".into()));
        ui::KillTimer(hwnd, TIMER);
        save(hwnd, &out.join("1-light.bmp"));

        let themes = [
            (2, "2-dark"),
            (1, "3-light-again"),
            (3, "4-contrast"),
            (2, "5-dark"),
        ];
        for (index, name) in themes {
            ui::SendMessageW(hwnd, ui::WM_COMMAND, (IDC_THEME + index) as usize, 0);
            pump();
            save(hwnd, &out.join(format!("{name}.bmp")));
            // Hover and press, as the buttons are told about them.
            let touched = [state.modes[1], state.quick[5], state.themes[0], state.save];
            for button in touched {
                ui::SendMessageW(button, ui::WM_MOUSEMOVE, 0, at(20, 20));
                gdi::UpdateWindow(button);
            }
            save(hwnd, &out.join(format!("{name}-hover.bmp")));
            for button in touched {
                ui::SendMessageW(button, ui::BM_SETSTATE, 1, 0);
                gdi::UpdateWindow(button);
            }
            save(hwnd, &out.join(format!("{name}-pressed.bmp")));
            for button in touched {
                ui::SendMessageW(button, ui::BM_SETSTATE, 0, 0);
                ui::SendMessageW(button, controls::WM_MOUSELEAVE, 0, 0);
            }
        }

        // Drag the volume: press low on the bar, then move right.
        let slider = state.main_slider;
        let mut all = RECT::default();
        ui::GetClientRect(slider, &mut all);
        let y = all.bottom * 3 / 4;
        EnableWindow(slider, 1);
        let position = || ui::SendMessageW(slider, TBM_GETPOS, 0, 0);
        ui::SendMessageW(slider, ui::WM_LBUTTONDOWN, 1, at(all.right / 4, y));
        let pressed = position();
        ui::SendMessageW(slider, ui::WM_MOUSEMOVE, 1, at(all.right * 3 / 4, y));
        let dragged = position();
        ui::SendMessageW(slider, ui::WM_LBUTTONUP, 0, at(all.right * 3 / 4, y));
        ui::SendMessageW(slider, ui::WM_KEYDOWN, 0x25, 0); // VK_LEFT
        println!(
            "slider: pressed {pressed}, dragged {dragged}, left arrow {}",
            position()
        );
        assert!(dragged > pressed + 30, "the slider did not follow the drag");
        assert_eq!(position(), dragged - 1);
        ui::DestroyWindow(hwnd);
        pump();
    }
}
