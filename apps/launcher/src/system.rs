#![allow(unsafe_code)]

use crate::actions::{
    daily_create_event, daily_create_note, daily_start_timer, jarvis_ask, jarvis_confirm,
    ActionBackend, JarvisTurn,
};
use crate::Config;
use daily_core::app::{Config as DailyConfig, Daily};
use daily_core::clock::ClockNow;
use daily_core::runtime::activity;
use jarvis_core::adapters::NativeLauncher;
use jarvis_core::macros::LocalMacros;
use jarvis_core::tools::ToolAdapters;
use jarvis_core::{JarvisCore, PermissionPolicy};
use notifications_core::settings::default_config;
use notifications_core::windows::{ToastBackend, WindowsPresence, DEFAULT_AUMID};
use notifications_core::{FixedActivity, Notifier};
use std::ptr::null;
use std::sync::Arc;
use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;

pub struct SystemActions {
    config: Config,
    jarvis: Option<Result<JarvisCore, String>>,
}

impl SystemActions {
    pub fn new(config: Config) -> Self {
        Self {
            config,
            jarvis: None,
        }
    }

    fn jarvis(&mut self) -> Result<&mut JarvisCore, String> {
        if self.jarvis.is_none() {
            self.jarvis = Some(build_jarvis(&self.config));
        }
        match self.jarvis.as_mut().expect("JARVIS initializer ran") {
            Ok(jarvis) => Ok(jarvis),
            Err(error) => Err(error.clone()),
        }
    }
}

impl ActionBackend for SystemActions {
    fn start_timer(&mut self, label: &str, duration_ms: u64, now: ClockNow) -> Result<(), String> {
        ensure_old_daily_closed()?;
        daily_start_timer(&mut build_daily()?, label, duration_ms, now)
    }

    fn create_note(&mut self, title: &str, text: &str, now: ClockNow) -> Result<String, String> {
        daily_create_note(&mut build_daily()?, title, text, now)
    }

    fn create_event(&mut self, text: &str, now: ClockNow) -> Result<String, String> {
        daily_create_event(&mut build_daily()?, text, now)
    }

    fn ask_jarvis(&mut self, prompt: &str) -> Result<JarvisTurn, String> {
        jarvis_ask(self.jarvis()?, prompt)
    }

    fn confirm_jarvis(&mut self, id: &str, approve: bool) -> Result<JarvisTurn, String> {
        jarvis_confirm(self.jarvis()?, id, approve)
    }
}

/// The old combined Daily app writes its own copy of the timers over ours.
/// Clock reads the file again first, so it can stay open.
fn ensure_old_daily_closed() -> Result<(), String> {
    let class = "LyfeOSDailyWindow\0".encode_utf16().collect::<Vec<_>>();
    if unsafe { FindWindowW(class.as_ptr(), null()) }.is_null() {
        return Ok(());
    }
    Err("Close the old Daily app first. No timer was created.".to_string())
}

/// Built for each action: the apps change the same files, and this program
/// stays open for days.
fn build_daily() -> Result<Daily<ToastBackend>, String> {
    let backend = ToastBackend::new(DEFAULT_AUMID).map_err(|error| error.to_string())?;
    let notifier = Notifier::new(
        default_config(),
        backend,
        Box::new(FixedActivity(activity(session_core::gaming()))),
        Box::new(WindowsPresence),
    );
    Daily::load(DailyConfig::for_user(), notifier).map_err(|error| error.to_string())
}

fn build_jarvis(config: &Config) -> Result<JarvisCore, String> {
    let mut policy = PermissionPolicy::default();
    for root in &config.jarvis_allow_roots {
        policy.allow_root(root.clone());
    }
    policy.set_write_enabled(config.jarvis_enable_write);
    policy.set_launch_enabled(config.jarvis_enable_launch);
    let mut adapters = ToolAdapters {
        launcher: Arc::new(NativeLauncher),
        ..ToolAdapters::default()
    };
    if let Some(macros) = LocalMacros::for_user() {
        adapters.macros = Arc::new(macros);
    }
    JarvisCore::builder()
        .with_policy(policy)
        .with_adapters(adapters)
        .build()
        .map_err(|error| error.to_string())
}
