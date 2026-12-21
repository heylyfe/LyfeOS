#![allow(unsafe_code)]

use super::WM_SMTC_EVENT;
use crate::{BackendError, MediaKind, PlaybackStatus};
use windows::core::HSTRING;
use windows::Foundation::TypedEventHandler;
use windows::Media::{
    MediaPlaybackStatus, MediaPlaybackType, SystemMediaTransportControls,
    SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::WinRT::{ISystemMediaTransportControlsInterop, RoGetActivationFactory};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemMediaInfo {
    pub kind: Option<MediaKind>,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playback: PlaybackStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemMediaCommand {
    Play,
    Pause,
    Next,
    Previous,
}

pub struct SystemMedia {
    control: SystemMediaTransportControls,
    button_token: i64,
}

impl SystemMedia {
    pub fn new(hwnd: HWND) -> Result<Self, BackendError> {
        let interop: ISystemMediaTransportControlsInterop = unsafe {
            RoGetActivationFactory(&HSTRING::from("Windows.Media.SystemMediaTransportControls"))
        }
        .map_err(|error| BackendError::new(format!("SMTC activation failed: {error}")))?;
        let control: SystemMediaTransportControls = unsafe { interop.GetForWindow(hwnd) }
            .map_err(|error| BackendError::new(format!("SMTC window interop failed: {error}")))?;
        let result = (|| -> Result<Self, BackendError> {
            control
                .SetIsEnabled(true)
                .map_err(|error| BackendError::new(format!("SMTC enable failed: {error}")))?;
            for result in [
                control.SetIsPlayEnabled(true),
                control.SetIsPauseEnabled(true),
                control.SetIsNextEnabled(true),
                control.SetIsPreviousEnabled(true),
            ] {
                result.map_err(|error| {
                    BackendError::new(format!("SMTC button setup failed: {error}"))
                })?;
            }
            let hwnd = hwnd.0 as usize;
            let handler = TypedEventHandler::<
                SystemMediaTransportControls,
                SystemMediaTransportControlsButtonPressedEventArgs,
            >::new(move |_, args| {
                let button = args.ok()?.Button()?;
                unsafe {
                    PostMessageW(
                        Some(HWND(hwnd as *mut std::ffi::c_void)),
                        WM_SMTC_EVENT,
                        WPARAM(button.0 as usize),
                        LPARAM(0),
                    )
                }
            });
            let button_token = control.ButtonPressed(&handler).map_err(|error| {
                BackendError::new(format!("SMTC handler setup failed: {error}"))
            })?;
            Ok(Self {
                control: control.clone(),
                button_token,
            })
        })();
        if result.is_err() {
            let _ = control.SetIsEnabled(false);
            let _ = control.SetPlaybackStatus(MediaPlaybackStatus::Closed);
        }
        result
    }

    pub fn update(&self, info: &SystemMediaInfo) -> Result<(), BackendError> {
        let Some(kind) = info.kind else {
            self.control
                .SetPlaybackStatus(MediaPlaybackStatus::Closed)
                .map_err(|error| BackendError::new(error.to_string()))?;
            return Ok(());
        };
        let status = match info.playback {
            PlaybackStatus::Playing => MediaPlaybackStatus::Playing,
            PlaybackStatus::Loading => MediaPlaybackStatus::Changing,
            PlaybackStatus::Idle | PlaybackStatus::Ended | PlaybackStatus::Error => {
                MediaPlaybackStatus::Stopped
            }
            PlaybackStatus::Paused => MediaPlaybackStatus::Paused,
        };
        self.control
            .SetPlaybackStatus(status)
            .map_err(|error| BackendError::new(error.to_string()))?;
        let updater = self
            .control
            .DisplayUpdater()
            .map_err(|error| BackendError::new(error.to_string()))?;
        updater
            .ClearAll()
            .map_err(|error| BackendError::new(error.to_string()))?;
        match kind {
            MediaKind::Audio => {
                updater
                    .SetType(MediaPlaybackType::Music)
                    .map_err(|error| BackendError::new(error.to_string()))?;
                let properties = updater
                    .MusicProperties()
                    .map_err(|error| BackendError::new(error.to_string()))?;
                properties
                    .SetTitle(&HSTRING::from(&info.title))
                    .map_err(|error| BackendError::new(error.to_string()))?;
                properties
                    .SetArtist(&HSTRING::from(&info.artist))
                    .map_err(|error| BackendError::new(error.to_string()))?;
                properties
                    .SetAlbumTitle(&HSTRING::from(&info.album))
                    .map_err(|error| BackendError::new(error.to_string()))?;
            }
            MediaKind::Video => {
                updater
                    .SetType(MediaPlaybackType::Video)
                    .map_err(|error| BackendError::new(error.to_string()))?;
                let properties = updater
                    .VideoProperties()
                    .map_err(|error| BackendError::new(error.to_string()))?;
                properties
                    .SetTitle(&HSTRING::from(&info.title))
                    .map_err(|error| BackendError::new(error.to_string()))?;
                properties
                    .SetSubtitle(&HSTRING::from(&info.artist))
                    .map_err(|error| BackendError::new(error.to_string()))?;
            }
            MediaKind::Image => return Ok(()),
        }
        updater
            .Update()
            .map_err(|error| BackendError::new(error.to_string()))
    }
}

impl Drop for SystemMedia {
    fn drop(&mut self) {
        let _ = self.control.RemoveButtonPressed(self.button_token);
        let _ = self.control.SetIsEnabled(false);
        let _ = self.control.SetPlaybackStatus(MediaPlaybackStatus::Closed);
    }
}

pub fn command(button: i32) -> Option<SystemMediaCommand> {
    if button == SystemMediaTransportControlsButton::Play.0 {
        Some(SystemMediaCommand::Play)
    } else if button == SystemMediaTransportControlsButton::Pause.0 {
        Some(SystemMediaCommand::Pause)
    } else if button == SystemMediaTransportControlsButton::Next.0 {
        Some(SystemMediaCommand::Next)
    } else if button == SystemMediaTransportControlsButton::Previous.0 {
        Some(SystemMediaCommand::Previous)
    } else {
        None
    }
}
