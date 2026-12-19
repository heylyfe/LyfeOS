//! Installed-application discovery.
//!
//! Sources, in priority order: Start Menu shortcuts (per-user and all-users),
//! Desktop shortcuts and PATH executables. No registry, no COM, no background
//! watcher; a refresh is a bounded directory walk triggered on demand.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::model::{Action, SearchItem, Source};

const MAX_SHORTCUTS: usize = 4000;
const MAX_PATH_APPS: usize = 1500;
const MAX_DEPTH: usize = 8;

/// Noise that clutters launchers without being launchable applications.
fn is_noise(stem: &str) -> bool {
    let lower = stem.to_ascii_lowercase();
    if lower.is_empty() || lower.starts_with('.') {
        return true;
    }
    const NOISE: &[&str] = &[
        "uninstall",
        "readme",
        "read me",
        "release notes",
        "changelog",
        "documentation",
        "license",
        "website",
        "help",
    ];
    NOISE.iter().any(|n| lower.contains(n))
}

fn stem_of(path: &Path) -> Option<String> {
    path.file_stem()
        .map(|s| s.to_string_lossy().trim().to_string())
        .filter(|s| !s.is_empty())
}

fn extension_of(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

fn category_of(root: &Path, shortcut: &Path) -> String {
    let parent = shortcut.parent().unwrap_or(root);
    let rel = parent.strip_prefix(root).unwrap_or(parent);
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .filter(|c| !c.is_empty() && c != "Programs")
        .collect();
    if parts.is_empty() {
        String::new()
    } else {
        parts.join(" / ")
    }
}

fn keywords_from(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 2)
        .map(|w| w.to_ascii_lowercase())
        .collect()
}

/// Walk one Start Menu/Desktop root for shortcuts.
fn collect_shortcuts(root: &Path, out: &mut Vec<SearchItem>) {
    if !root.is_dir() {
        return;
    }
    let mut stack: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        if out.len() >= MAX_SHORTCUTS {
            return;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_dir() {
                if depth < MAX_DEPTH {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            let ext = extension_of(&path);
            if ext != "lnk" && ext != "url" && ext != "appref-ms" {
                continue;
            }
            let Some(stem) = stem_of(&path) else {
                continue;
            };
            if is_noise(&stem) {
                continue;
            }
            let category = category_of(root, &path);
            let subtitle = match (category.is_empty(), ext.as_str()) {
                (true, "lnk") => "App".to_string(),
                (true, other) => format!("App ({other})"),
                (false, "lnk") => format!("App · {category}"),
                (false, other) => format!("App · {category} ({other})"),
            };
            let mut keywords = keywords_from(&stem);
            keywords.extend(keywords_from(&category));
            let id = format!("app:{}", path.to_string_lossy().to_ascii_lowercase());
            out.push(
                SearchItem::new(
                    id,
                    stem,
                    subtitle,
                    Source::App,
                    Action::OpenPath(path.clone()),
                )
                .with_path(Some(path))
                .with_keywords(keywords),
            );
            if out.len() >= MAX_SHORTCUTS {
                return;
            }
        }
    }
}

/// Executables found on PATH, so `notepad`, `code`, `winget` ... work even
/// without a Start Menu entry.
fn collect_path_executables(path_dirs: &[PathBuf], out: &mut Vec<SearchItem>, seen: &HashSet<String>) {
    let mut added = 0usize;
    let mut visited_dirs = HashSet::new();
    for dir in path_dirs {
        if added >= MAX_PATH_APPS {
            return;
        }
        let lower = dir.to_string_lossy().to_ascii_lowercase();
        if !visited_dirs.insert(lower) || !dir.is_dir() {
            continue;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if added >= MAX_PATH_APPS {
                return;
            }
            let path = entry.path();
            let ext = extension_of(&path);
            if !matches!(ext.as_str(), "exe" | "cmd" | "bat" | "com") {
                continue;
            }
            let Some(stem) = stem_of(&path) else {
                continue;
            };
            if is_noise(&stem) || seen.contains(&stem.to_ascii_lowercase()) {
                continue;
            }
            let id = format!("app:cmd:{}", path.to_string_lossy().to_ascii_lowercase());
            out.push(
                SearchItem::new(
                    id,
                    stem,
                    format!("Command · {}", dir.display()),
                    Source::App,
                    Action::OpenPath(path.clone()),
                )
                .with_path(Some(path))
                .with_keywords(vec!["command".into(), "terminal".into(), "shell".into()]),
            );
            added += 1;
        }
    }
}

/// Build the application list. Deterministic order: shortcuts first, then
/// PATH executables; duplicate titles keep the first (shortcut) entry.
pub fn discover(app_roots: &[PathBuf], path_dirs: &[PathBuf], include_path: bool) -> Vec<SearchItem> {
    let mut items = Vec::new();
    for root in app_roots {
        collect_shortcuts(root, &mut items);
    }
    let mut seen: HashSet<String> = HashSet::new();
    items.retain(|item| seen.insert(crate::rank::normalize_app_title(&item.title)));
    if include_path {
        collect_path_executables(path_dirs, &mut items, &seen);
    }
    items.sort_by(|a, b| {
        a.title
            .to_ascii_lowercase()
            .cmp(&b.title.to_ascii_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    items
}

/// Recent shortcuts from the shell's Recent folder, newest first.
pub fn discover_recent(recent_dir: &Path, limit: usize) -> Vec<SearchItem> {
    let Ok(entries) = fs::read_dir(recent_dir) else {
        return Vec::new();
    };
    let mut files: Vec<(u64, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if extension_of(&path) != "lnk" {
                return None;
            }
            let modified = entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            Some((modified, path))
        })
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    files
        .into_iter()
        .take(limit)
        .filter_map(|(_, path)| {
            let stem = stem_of(&path)?;
            if is_noise(&stem) {
                return None;
            }
            let id = format!("recent:{}", path.to_string_lossy().to_ascii_lowercase());
            Some(
                SearchItem::new(
                    id,
                    stem,
                    "Recent".to_string(),
                    Source::File,
                    Action::OpenPath(path.clone()),
                )
                .with_path(Some(path))
                .with_keywords(vec!["recent".into(), "history".into()]),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "lyfe-search-apps-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn touch(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"stub").unwrap();
    }

    #[test]
    fn discovers_shortcuts_with_categories_and_dedupes_titles() {
        let root = temp_dir("sm");
        touch(&root.join("Chrome.lnk"));
        touch(&root.join("Accessories/Notepad.lnk"));
        touch(&root.join("Accessories/Uninstall Tool.lnk"));
        touch(&root.join("notes.txt"));
        let items = discover(&[root.clone()], &[], false);
        let titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(titles, vec!["Chrome", "Notepad"]);
        let notepad = items.iter().find(|i| i.title == "Notepad").unwrap();
        assert!(notepad.subtitle.contains("Accessories"));
        assert_eq!(notepad.source, Source::App);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn path_executables_are_added_after_shortcuts_without_title_dupes() {
        let sm = temp_dir("sm2");
        let bin = temp_dir("bin2");
        touch(&sm.join("Alpha.lnk"));
        touch(&bin.join("alpha.exe"));
        touch(&bin.join("beta.exe"));
        touch(&bin.join("gamma.dll"));
        let items = discover(&[sm.clone()], &[bin.clone()], true);
        let titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
        assert!(titles.contains(&"Alpha"));
        assert!(titles.contains(&"beta"));
        assert!(!titles.contains(&"alpha"), "duplicate title kept shortcut");
        assert!(!titles.contains(&"gamma"));
        let _ = fs::remove_dir_all(&sm);
        let _ = fs::remove_dir_all(&bin);
    }

    #[test]
    fn dedupes_shortcut_variants_but_keeps_distinct_editions() {
        let root = temp_dir("dedupe");
        touch(&root.join("Foo.lnk"));
        touch(&root.join(" foo .lnk"));
        touch(&root.join("Foo - Shortcut.lnk"));
        touch(&root.join("Foo Nightly.lnk"));
        let items = discover(&[root.clone()], &[], false);
        let titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
        // "Foo.lnk", " foo .lnk", "Foo - Shortcut.lnk" all normalize to "foo" -> one entry.
        let foo_count = titles.iter().filter(|t| t.to_ascii_lowercase().trim() == "foo").count();
        assert_eq!(foo_count, 1, "expected one Foo entry, got {titles:?}");
        // "Foo Nightly.lnk" normalizes to "foo nightly" -> survives separately.
        assert!(titles.iter().any(|t| t.to_ascii_lowercase().contains("nightly")), "{titles:?}");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_roots_are_ignored() {
        let items = discover(&[PathBuf::from(r"Z:\definitely-not-here")], &[], true);
        assert!(items.is_empty());
    }
}
