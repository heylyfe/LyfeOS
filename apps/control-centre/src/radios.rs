//! Wi-Fi and Bluetooth, through `Windows.Devices.Radios`. Windows answers
//! slowly, so a thread asks and posts what it finds back to the window.

use std::sync::mpsc::{channel, Sender};
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

/// `wparam` is Wi-Fi and `lparam` Bluetooth, each a [`Switch`] number.
pub const WM_RADIOS: u32 = WM_APP + 1;
/// Windows refused the change to the kind in `wparam`.
pub const WM_RADIO_REFUSED: u32 = WM_APP + 2;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    /// Not there, or Windows will not say.
    Unknown,
    Off,
    On,
}

impl Switch {
    pub fn from_number(number: usize) -> Self {
        match number {
            1 => Self::Off,
            2 => Self::On,
            _ => Self::Unknown,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    WiFi,
    Bluetooth,
}

impl Kind {
    fn matches(self, radio: &Radio) -> bool {
        radio.Kind().is_ok_and(|kind| match self {
            Self::WiFi => kind == RadioKind::WiFi,
            Self::Bluetooth => kind == RadioKind::Bluetooth,
        })
    }
}

/// `None` only looks. The thread ends when the sender is dropped.
pub type Request = Option<(Kind, bool)>;

pub fn start(window: HWND) -> Sender<Request> {
    let (sender, requests) = channel::<Request>();
    let window = window as isize;
    std::thread::spawn(move || {
        let post = |message, wparam, lparam| unsafe {
            PostMessageW(window as HWND, message, wparam, lparam);
        };
        for request in requests {
            if let Some((kind, on)) = request {
                if !set(kind, on).unwrap_or(false) {
                    post(WM_RADIO_REFUSED, kind as usize, 0);
                }
            }
            let radios = all().unwrap_or_default();
            let wifi = state(&radios, Kind::WiFi) as usize;
            let bluetooth = state(&radios, Kind::Bluetooth) as isize;
            post(WM_RADIOS, wifi, bluetooth);
        }
    });
    sender
}

fn all() -> windows::core::Result<Vec<Radio>> {
    Ok(Radio::GetRadiosAsync()?.join()?.into_iter().collect())
}

fn state(radios: &[Radio], kind: Kind) -> Switch {
    let states = radios.iter().filter(|radio| kind.matches(radio));
    states.fold(Switch::Unknown, |found, radio| match radio.State() {
        Ok(RadioState::On) => Switch::On,
        Ok(RadioState::Off) if found == Switch::Unknown => Switch::Off,
        _ => found,
    })
}

/// Whether every radio of this kind changed.
fn set(kind: Kind, on: bool) -> windows::core::Result<bool> {
    if Radio::RequestAccessAsync()?.join()? != RadioAccessStatus::Allowed {
        return Ok(false);
    }
    let state = if on { RadioState::On } else { RadioState::Off };
    let mut changed = false;
    for radio in all()?.iter().filter(|radio| kind.matches(radio)) {
        if radio.SetStateAsync(state)?.join()? != RadioAccessStatus::Allowed {
            return Ok(false);
        }
        changed = true;
    }
    Ok(changed)
}
