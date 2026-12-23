//! The brightness of the screens themselves, through the monitor's own
//! controls (DDC/CI). A monitor takes a moment to answer, so a thread asks.

use std::sync::mpsc::{channel, Sender};
use std::thread::JoinHandle;
use windows_sys::Win32::Devices::Display as display;
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// `wparam` is the brightness in percent, or [`NONE`].
pub const WM_BRIGHTNESS: u32 = WM_APP + 3;
/// No screen can be asked, such as a TV or a laptop's own panel.
pub const NONE: usize = usize::MAX;

pub struct Screens {
    sender: Option<Sender<Option<u32>>>,
    thread: Option<JoinHandle<()>>,
}

impl Screens {
    pub fn start(window: HWND) -> Self {
        let (sender, requests) = channel::<Option<u32>>();
        let window = window as isize;
        let thread = std::thread::spawn(move || {
            while let Ok(mut request) = requests.recv() {
                // A drag asks faster than a monitor answers: only the last counts.
                while let Ok(newer) = requests.try_recv() {
                    request = newer.or(request);
                }
                if request.is_some_and(set) {
                    continue;
                }
                // Asked to look, or a screen refused: say how bright it is.
                unsafe {
                    PostMessageW(window as HWND, WM_BRIGHTNESS, level(), 0);
                }
            }
        });
        let screens = Self {
            sender: Some(sender),
            thread: Some(thread),
        };
        screens.look();
        screens
    }

    fn send(&self, request: Option<u32>) {
        if let Some(sender) = &self.sender {
            // Fails only if the thread is gone; then the slider does nothing.
            let _ = sender.send(request);
        }
    }

    /// Answers with [`WM_BRIGHTNESS`].
    pub fn look(&self) {
        self.send(None);
    }

    /// Sets every screen that listens.
    pub fn set(&self, percent: u32) {
        self.send(Some(percent));
    }
}

impl Drop for Screens {
    /// Waits, so that closing the window right after a drag keeps the change.
    fn drop(&mut self) {
        self.sender = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// The first screen speaks for all of them.
fn level() -> usize {
    let mut level = NONE;
    each_monitor(|_, low, now, high| {
        if level == NONE {
            let range = high - low;
            level = (((now - low) * 100 + range / 2) / range) as usize;
        }
    });
    level
}

/// Whether every screen that answers changed.
fn set(percent: u32) -> bool {
    let mut changed = true;
    each_monitor(|monitor, low, now, high| {
        let new = low + ((high - low) * percent.min(100) + 50) / 100;
        changed &= new == now || unsafe { display::SetMonitorBrightness(monitor, new) } != 0;
    });
    changed
}

/// Every monitor that answers, with its lowest, present and highest value.
fn each_monitor(mut act: impl FnMut(*mut core::ffi::c_void, u32, u32, u32)) {
    unsafe extern "system" fn add(screen: HMONITOR, _: HDC, _: *mut RECT, screens: LPARAM) -> i32 {
        (*(screens as *mut Vec<HMONITOR>)).push(screen);
        1
    }
    let mut screens: Vec<HMONITOR> = Vec::new();
    unsafe {
        let list = &raw mut screens as LPARAM;
        EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(add), list);
        for screen in screens {
            let mut count = 0;
            if display::GetNumberOfPhysicalMonitorsFromHMONITOR(screen, &mut count) == 0
                || count == 0
            {
                continue;
            }
            let mut monitors = vec![display::PHYSICAL_MONITOR::default(); count as usize];
            let list = monitors.as_mut_ptr();
            if display::GetPhysicalMonitorsFromHMONITOR(screen, count, list) == 0 {
                continue;
            }
            for monitor in &monitors {
                let monitor = monitor.hPhysicalMonitor;
                let (mut low, mut now, mut high) = (0, 0, 0);
                let answered =
                    display::GetMonitorBrightness(monitor, &mut low, &mut now, &mut high) != 0;
                if answered && low < high && (low..=high).contains(&now) {
                    act(monitor, low, now, high);
                }
            }
            display::DestroyPhysicalMonitors(count, list);
        }
    }
}
