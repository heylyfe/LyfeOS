//! The parts of Control Centre that do not need a window.

use network_diagnostics::{Adapter, AdapterKind, Connectivity};
use settings::{
    MemoryPersistence, PerUserConfigBackend, Registry, SettingValue, SettingsStore,
    ThemeSettingsProvider, THEME_SETTING,
};
use std::fs;
use std::io;
use std::path::Path;
use workspaces_core::{setup_path, Workspace};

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

pub fn save_layout(folder: &Path, layout: &Workspace) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let path = setup_path(folder, &layout.name);
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, layout.to_toml())?;
    fs::rename(temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use workspaces_core::{
        apply, capture_places, layout_map, DenyList, FakeWindow, HeadlessDesktop, Monitor, Rect,
        WindowId,
    };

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
        assert!(capture_places(&desktop, "empty", &DenyList::default()).is_err());
        desktop
            .monitors
            .push(Monitor::virtual_screen("one", 0, 1920, 1080, 96));
        let place = Rect::new(101, 53, 1313, 877);
        for (id, frame) in [(1, Rect::new(0, 0, 1920, 1080)), (2, place)] {
            let window = FakeWindow::new(id, &format!("C:\\app{id}.exe"), frame);
            desktop.windows.insert(WindowId(id), window);
        }
        let layout = capture_places(&desktop, "../CON: été", &DenyList::default()).unwrap();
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
