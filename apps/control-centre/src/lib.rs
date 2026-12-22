//! The parts of Control Centre that do not need a window.

use network_diagnostics::{Adapter, AdapterKind, Connectivity};
use settings::{
    MemoryPersistence, PerUserConfigBackend, Registry, SettingValue, SettingsStore,
    ThemeSettingsProvider, THEME_SETTING,
};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use workspaces_core::{
    capture, DenyList, Desktop, Layout, Monitor, Rect, WindowState, Workspace, ZoneFrac,
};

pub const THEMES: [(&str, &str); 4] = [
    ("system", "Windows"),
    ("light", "Light"),
    ("dark", "Dark"),
    ("high-contrast", "Contrast"),
];

fn theme_store(
    path: &Path,
) -> Result<SettingsStore<PerUserConfigBackend, MemoryPersistence>, String> {
    let mut registry = Registry::new();
    registry
        .register_provider(&ThemeSettingsProvider)
        .map_err(|error| error.to_string())?;
    SettingsStore::open(
        registry,
        PerUserConfigBackend::new(path),
        MemoryPersistence::new(),
    )
    .map_err(|error| error.to_string())
}

pub fn theme(path: &Path) -> Result<String, String> {
    let value = theme_store(path)?
        .get(THEME_SETTING)
        .map_err(|error| error.to_string())?;
    Ok(value.as_str().unwrap_or("system").to_owned())
}

pub fn set_theme(path: &Path, theme: &str) -> Result<(), String> {
    theme_store(path)?
        .set(THEME_SETTING, SettingValue::from(theme), Default::default())
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// One sentence about the connection.
pub fn connection_text(adapters: &[Adapter], connectivity: Connectivity) -> String {
    let up = |kind| {
        adapters
            .iter()
            .any(|adapter| adapter.is_up() && !adapter.gateways.is_empty() && adapter.kind == kind)
    };
    let how = if up(AdapterKind::Ethernet) {
        " by cable"
    } else if up(AdapterKind::Wireless) {
        " by Wi-Fi"
    } else {
        ""
    };
    if connectivity.has_internet() {
        format!("Connected to the internet{how}")
    } else if connectivity.has_local_connectivity() || !how.is_empty() {
        format!("Connected{how}, but Windows sees no internet")
    } else {
        "Not connected".into()
    }
}

/// Saved layouts, by name. Files that cannot be read are listed as problems.
pub fn layouts(folder: &Path) -> (Vec<Workspace>, Vec<String>) {
    let (mut layouts, mut problems) = (Vec::new(), Vec::new());
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|extension| extension != "toml") {
            continue;
        }
        let read = fs::read_to_string(&path)
            .map_err(|error| error.to_string())
            .and_then(|text| Workspace::from_toml(&text).map_err(|error| error.to_string()));
        match read {
            Ok(layout) => layouts.push(layout),
            Err(error) => problems.push(format!(
                "{} could not be read: {error}",
                path.file_name().unwrap_or_default().to_string_lossy()
            )),
        }
    }
    layouts.sort_by_key(|layout: &Workspace| layout.name.to_lowercase());
    (layouts, problems)
}

/// A layout in desktop pixels, for drawing a small map of it.
pub struct LayoutMap {
    pub bounds: Rect,
    pub screens: Vec<Rect>,
    /// Largest first, so small windows stay visible on top.
    pub windows: Vec<Rect>,
}

pub fn layout_map(layout: &Workspace) -> LayoutMap {
    let (mut screens, mut windows) = (Vec::<Rect>::new(), Vec::<Rect>::new());
    for monitor in &layout.monitors {
        // A hand-written layout may not say where its screen is.
        let area = monitor.last_work_area.unwrap_or_else(|| {
            let left = screens.iter().map(|screen| screen.right).max().unwrap_or(0);
            Rect::new(left, 0, left + 1920, 1080)
        });
        screens.push(area);
        let across = |part: f64| area.left + (part * f64::from(area.width())).round() as i32;
        let down = |part: f64| area.top + (part * f64::from(area.height())).round() as i32;
        for (index, zone) in monitor.layout.zones().iter().enumerate() {
            let used =
                |rule: &workspaces_core::Rule| rule.monitor == monitor.id && rule.zone == index;
            if layout.rules.iter().any(used) {
                windows.push(Rect::new(
                    across(zone.left),
                    down(zone.top),
                    across(zone.right),
                    down(zone.bottom),
                ));
            }
        }
    }
    let size = |rect: &Rect| i64::from(rect.width()) * i64::from(rect.height());
    windows.sort_by_key(|window| std::cmp::Reverse(size(window)));
    let bounds = screens
        .iter()
        .copied()
        .reduce(|a, b| {
            Rect::new(
                a.left.min(b.left),
                a.top.min(b.top),
                a.right.max(b.right),
                a.bottom.max(b.bottom),
            )
        })
        .unwrap_or(Rect::new(0, 0, 1920, 1080));
    LayoutMap {
        bounds,
        screens,
        windows,
    }
}

/// The file for a layout name, safe on Windows whatever the user typed.
pub fn layout_path(folder: &Path, name: &str) -> PathBuf {
    let safe: String = name
        .trim()
        .chars()
        .take(60)
        .map(|c| {
            if c.is_alphanumeric() || " -_".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    // The ending keeps reserved names such as CON and NUL usable.
    folder.join(format!("{} layout.toml", safe.trim()))
}

/// The windows on screen now, each in the place it has now.
pub fn capture_layout(
    desktop: &dyn Desktop,
    name: &str,
    deny: &DenyList,
) -> Result<Workspace, String> {
    let windows = desktop.windows().map_err(|error| error.to_string())?;
    let places = |monitor: &Monitor| {
        let area = monitor.work_area;
        let across = |x: i32| fraction(x - area.left, area.width());
        let down = |y: i32| fraction(y - area.top, area.height());
        let mut zones: Vec<_> = windows
            .iter()
            .filter(|window| window.state != WindowState::Minimized)
            .map(|window| ZoneFrac {
                left: across(window.frame.left),
                top: down(window.frame.top),
                right: across(window.frame.right),
                bottom: down(window.frame.bottom),
            })
            .filter(|zone| zone.left < zone.right && zone.top < zone.bottom)
            .collect();
        // `capture` gives a tie to the first zone, so a small window over a
        // large one must come first to keep its own place.
        zones.sort_by(|a, b| area_of(a).total_cmp(&area_of(b)));
        if zones.is_empty() {
            Layout::Grid {
                columns: 1,
                rows: 1,
                gap: 0,
            }
        } else {
            Layout::Custom { zones, gap: 0 }
        }
    };
    let layout = capture(desktop, name, &places, deny).map_err(|error| error.to_string())?;
    if layout.rules.is_empty() {
        return Err("no app windows are open".into());
    }
    layout.validate().map_err(|error| error.to_string())?;
    Ok(layout)
}

fn area_of(zone: &ZoneFrac) -> f64 {
    (zone.right - zone.left) * (zone.bottom - zone.top)
}

fn fraction(part: i32, whole: i32) -> f64 {
    (f64::from(part) / f64::from(whole.max(1))).clamp(0.0, 1.0)
}

pub fn save_layout(folder: &Path, layout: &Workspace) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let path = layout_path(folder, &layout.name);
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, layout.to_toml())?;
    fs::rename(temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use workspaces_core::{apply, FakeWindow, HeadlessDesktop, Rect, WindowId};

    #[test]
    fn theme_is_saved_beside_other_settings() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("config.json");
        assert_eq!(theme(&path).unwrap(), "system");
        for (id, _) in THEMES {
            set_theme(&path, id).unwrap();
            assert_eq!(theme(&path).unwrap(), id);
        }
        assert!(set_theme(&path, "purple").is_err());
    }

    #[test]
    fn connection_is_plain_words() {
        let mut wifi = Adapter::new("1", "Wi-Fi");
        wifi.kind = AdapterKind::Wireless;
        wifi.state = network_diagnostics::AdapterState::Up;
        wifi.gateways.push("192.168.1.1".parse().unwrap());
        let online = Connectivity::new(Connectivity::IPV4_INTERNET);
        let nothing = Connectivity::new(0);
        let adapters = [wifi];
        assert_eq!(
            connection_text(&adapters, online),
            "Connected to the internet by Wi-Fi"
        );
        assert_eq!(
            connection_text(&adapters, nothing),
            "Connected by Wi-Fi, but Windows sees no internet"
        );
        assert_eq!(connection_text(&[], nothing), "Not connected");
    }

    #[test]
    fn layouts_round_trip_and_bad_files_are_reported() {
        let folder = tempfile::tempdir().unwrap();
        let mut desktop = HeadlessDesktop::default();
        assert!(capture_layout(&desktop, "empty", &DenyList::default()).is_err());
        desktop
            .monitors
            .push(Monitor::virtual_screen("one", 0, 1920, 1080, 96));
        let place = Rect::new(101, 53, 1313, 877);
        for (id, frame) in [(1, Rect::new(0, 0, 1920, 1080)), (2, place)] {
            let window = FakeWindow::new(id, &format!("C:\\app{id}.exe"), frame);
            desktop.windows.insert(WindowId(id), window);
        }
        let layout = capture_layout(&desktop, "../CON: été", &DenyList::default()).unwrap();
        save_layout(folder.path(), &layout).unwrap();
        save_layout(folder.path(), &layout).unwrap();
        fs::write(folder.path().join("bad.toml"), "nonsense").unwrap();
        let (found, problems) = layouts(folder.path());
        assert_eq!(found, [layout]);
        assert_eq!(problems.len(), 1);
        // The map shows the big window first, then the small one, in place.
        let map = layout_map(&found[0]);
        assert_eq!(map.screens, [map.bounds]);
        assert_eq!(map.windows.len(), 2);
        assert_eq!(map.windows[1], place);
        // Applying it puts a moved window back where it was.
        let moved = desktop.windows.get_mut(&WindowId(2)).unwrap();
        moved.window.frame = Rect::new(0, 0, 400, 300);
        apply(&found[0], &mut desktop, &DenyList::default()).unwrap();
        assert_eq!(desktop.windows[&WindowId(2)].window.frame, place);
        assert!(folder.path().join("___CON_ été layout.toml").is_file());
    }
}
