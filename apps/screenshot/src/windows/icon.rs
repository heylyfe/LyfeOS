use design_tokens::ui::win32::window_icons;
use design_tokens::ui::IconKind;
use std::sync::OnceLock;
use windows_sys::Win32::UI::WindowsAndMessaging::HICON;

static ICONS: OnceLock<(usize, usize)> = OnceLock::new();

fn icons() -> (usize, usize) {
    *ICONS.get_or_init(|| {
        let (big, small) = window_icons(IconKind::Screenshot);
        (big as usize, small as usize)
    })
}

pub fn handle() -> HICON {
    icons().0 as HICON
}

pub fn small_handle() -> HICON {
    icons().1 as HICON
}
