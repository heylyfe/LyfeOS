use crate::{Item, ItemKind};
use std::fs;
use std::path::{Path, PathBuf};

pub fn default_install_root() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .map(|base| base.join("Programs").join("LyfeOS"))
}

pub fn installed_apps(root: &Path) -> Vec<Item> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in entries.flatten().take(128) {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() {
            continue;
        }
        let app_root = entry.path();
        let Some(id) = app_root.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !valid_id(id) {
            continue;
        }
        let stable_launcher = app_root.join("launch.exe");
        let Ok(metadata) = fs::symlink_metadata(&stable_launcher) else {
            continue;
        };
        if !metadata.is_file() || setup_launcher::resolve(&app_root).is_err() {
            continue;
        }
        let kind = match id {
            "workspaces" => ItemKind::Workspace,
            "jarvis" | "jarvis-host" => ItemKind::Jarvis,
            _ => ItemKind::LyfeOsApp,
        };
        let subtitle = match kind {
            ItemKind::Workspace => format!("Workspaces · {id}"),
            ItemKind::Jarvis => format!("Local assistant · {id}"),
            _ => format!("Installed app · {id}"),
        };
        items.push(
            Item::new(
                format!("lyfeos:{id}"),
                display_name(id),
                subtitle,
                kind,
                stable_launcher,
            )
            .with_keywords(vec![id.to_string(), "lyfeos".to_string()]),
        );
    }
    items
}

/// Whether `item` is the Start menu shortcut that Setup made for one of our
/// `own` apps, which is in the list already.
pub fn is_shortcut_of(item: &Item, own: &[Item]) -> bool {
    let folder = item.target.path().and_then(Path::parent);
    folder.is_some_and(|folder| folder.ends_with("LyfeOS"))
        && own
            .iter()
            .any(|app| app.title.eq_ignore_ascii_case(&item.title))
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 32
        && id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn display_name(id: &str) -> String {
    match id {
        "jarvis" | "jarvis-host" => "JARVIS".to_string(),
        "workspaces" => "Workspaces".to_string(),
        "setup" => "Setup".to_string(),
        "explorer" => "Explorer".to_string(),
        "search" => "Search".to_string(),
        "storage" => "Storage".to_string(),
        "settings" => "Settings".to_string(),
        "packages" => "Packages".to_string(),
        "clipboard" => "Clipboard".to_string(),
        "screenshot" => "Screenshot".to_string(),
        "notepad" => "Notepad".to_string(),
        "daily" => "Daily".to_string(),
        "calculator" => "Calculator".to_string(),
        "clock" => "Clock".to_string(),
        "notes" => "Notes".to_string(),
        "calendar" => "Calendar".to_string(),
        _ => id
            .split('-')
            .map(|part| {
                let mut chars = part.chars();
                chars
                    .next()
                    .map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}
