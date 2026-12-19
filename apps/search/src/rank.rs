//! Ranking helpers shared by every file provider and the app catalog.
//!
//! Two problems this solves:
//! - machine-internal paths (build caches, VCS metadata, T3 worktrees) are
//!   noisy in a launcher; they are *downranked*, never hidden, so an explicit
//!   search can still reach them;
//! - Start Menu shortcuts often describe the same app several times; titles
//!   are normalized before deduplication.

use std::path::Path;

/// Path components that almost always indicate machine-internal content
/// (VCS metadata, build output, tool caches). Each occurrence costs 400.
const STRONG_COMPONENTS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "incremental",
    ".t3",
    "worktrees",
    "cargo-target",
    ".cargo",
    ".rustup",
    ".nuget",
    ".gradle",
];

/// Path components that often indicate generated or cached content. Each
/// occurrence costs 100.
const MEDIUM_COMPONENTS: &[&str] = &[
    "build",
    "dist",
    "cache",
    ".cache",
    "temp",
    "tmp",
    "deps",
    "debug",
    "release",
    "appdata",
    "packages",
];

const STRONG_PENALTY: i64 = 400;
const STRONG_CAP: i64 = 600;
const MEDIUM_PENALTY: i64 = 100;
const MEDIUM_CAP: i64 = 200;
const TOTAL_CAP: i64 = 600;

/// True when a path contains a component that is machine-internal rather than
/// user content. Comparison is case-insensitive per component.
pub fn is_internal_path(path: &Path) -> bool {
    path.components().any(|component| {
        let name = component.as_os_str().to_string_lossy().to_ascii_lowercase();
        STRONG_COMPONENTS.contains(&name.as_str()) || MEDIUM_COMPONENTS.contains(&name.as_str())
    })
}

/// Score penalty (>= 0) for a result at `path`. Callers subtract it; they
/// never drop the result. Capped so deeply nested internals do not sink an
/// explicit match below every unrelated item.
pub fn path_penalty(path: &Path) -> i64 {
    let mut strong_count: i64 = 0;
    let mut medium_count: i64 = 0;
    for component in path.components() {
        let name = component.as_os_str().to_string_lossy().to_ascii_lowercase();
        if STRONG_COMPONENTS.contains(&name.as_str()) {
            strong_count += 1;
        } else if MEDIUM_COMPONENTS.contains(&name.as_str()) {
            medium_count += 1;
        }
    }
    let strong = (strong_count * STRONG_PENALTY).min(STRONG_CAP);
    let medium = (medium_count * MEDIUM_PENALTY).min(MEDIUM_CAP);
    (strong + medium).min(TOTAL_CAP)
}

/// Normalize an app title for shortcut deduplication: case-fold, trim,
/// collapse whitespace, drop a trailing "- Shortcut" and surrounding quotes.
/// Must not merge genuinely distinct editions (e.g. "Nightly" vs stable).
pub fn normalize_app_title(title: &str) -> String {
    let trimmed = title.trim();
    // Strip one layer of surrounding quotes (single or double).
    let unquoted = if trimmed.len() >= 2 {
        let bytes = trimmed.as_bytes();
        let first = bytes[0];
        let last = bytes[bytes.len() - 1];
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            &trimmed[1..trimmed.len() - 1]
        } else {
            trimmed
        }
    } else {
        trimmed
    };
    // Lowercase and collapse all whitespace runs to a single space.
    let collapsed: String = unquoted
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    // Strip a trailing "- shortcut" or bare "shortcut" suffix.
    let without_suffix = if let Some(stripped) = collapsed.strip_suffix("- shortcut") {
        stripped.trim_end()
    } else if let Some(stripped) = collapsed.strip_suffix(" shortcut") {
        stripped.trim_end()
    } else if collapsed == "shortcut" {
        ""
    } else {
        &collapsed
    };
    without_suffix.to_string()
}

/// Normalize a raw query for exact-match comparison: trim, strip one layer of
/// surrounding quotes, lowercase, and unify path separators to backslash.
pub fn normalize_query(raw: &str) -> String {
    let trimmed = raw.trim();
    let unquoted = if trimmed.len() >= 2 {
        let bytes = trimmed.as_bytes();
        let first = bytes[0];
        let last = bytes[bytes.len() - 1];
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            &trimmed[1..trimmed.len() - 1]
        } else {
            trimmed
        }
    } else {
        trimmed
    };
    unquoted.to_lowercase().replace('/', "\\")
}

/// Explicit-match boost shared by every file provider: a full-path, file-name,
/// stem or extension match should outrank a merely fuzzy one.
pub fn exact_match_boost(path: &Path, name: &str, raw_query: &str) -> i64 {
    let normalized = normalize_query(raw_query);
    if normalized.is_empty() {
        return 0;
    }
    let last_component = normalized.rsplit('\\').next().unwrap_or(&normalized);
    let query_extension = Path::new(last_component)
        .extension()
        .map(|ext| ext.to_string_lossy().to_lowercase());
    let mut boost = 0i64;
    let full_path = path.to_string_lossy().to_lowercase().replace('/', "\\");
    if full_path == normalized {
        boost = boost.saturating_add(900);
    }
    let name_lower = name.to_lowercase();
    if name_lower == normalized || name_lower == last_component {
        boost = boost.saturating_add(700);
    }
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if stem == normalized {
        boost = boost.saturating_add(500);
    }
    if let (Some(query_ext), Some(file_ext)) = (
        query_extension,
        path.extension().map(|e| e.to_string_lossy().to_lowercase()),
    ) {
        if query_ext == file_ext {
            boost = boost.saturating_add(250);
        }
    }
    boost
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn normal_documents_path_has_zero_penalty() {
        let path = PathBuf::from(r"C:\Users\Nathan\Documents\report.pdf");
        assert_eq!(path_penalty(&path), 0);
        assert!(!is_internal_path(&path));
    }

    #[test]
    fn t3_worktrees_path_is_internal_and_penalized() {
        let path = PathBuf::from(r"C:\Users\Nathan\.t3\worktrees\LyfeOS\app\src\main.rs");
        assert!(is_internal_path(&path));
        // .t3 (strong) + worktrees (strong) = 800, capped at 600.
        assert_eq!(path_penalty(&path), 600);
    }

    #[test]
    fn target_debug_path_is_penalized() {
        let path = PathBuf::from(r"C:\project\target\debug\app.exe");
        assert!(is_internal_path(&path));
        // target (strong=400) + debug (medium=100) = 500.
        assert_eq!(path_penalty(&path), 500);
    }

    #[test]
    fn penalty_respects_caps() {
        // Many strong components: 4 * 400 = 1600, strong cap 600, total cap 600.
        let many_strong = PathBuf::from(r"C:\a\.git\node_modules\target\.t3\worktrees\x\file.txt");
        assert_eq!(path_penalty(&many_strong), 600);

        // Many medium components: 5 * 100 = 500, medium cap 200, total 200.
        let many_medium = PathBuf::from(r"C:\a\build\dist\cache\temp\tmp\file.txt");
        assert_eq!(path_penalty(&many_medium), 200);

        // Mixed: strong cap 600 + medium cap 200 = 800, total cap 600.
        let mixed = PathBuf::from(r"C:\a\.git\target\build\dist\cache\file.txt");
        assert_eq!(path_penalty(&mixed), 600);
    }

    #[test]
    fn single_strong_component() {
        let path = PathBuf::from(r"C:\repo\.git\config");
        assert!(is_internal_path(&path));
        assert_eq!(path_penalty(&path), 400);
    }

    #[test]
    fn single_medium_component() {
        let path = PathBuf::from(r"C:\project\build\out.bin");
        assert!(is_internal_path(&path));
        assert_eq!(path_penalty(&path), 100);
    }

    #[test]
    fn case_insensitive_component_matching() {
        let path = PathBuf::from(r"C:\Repo\.GIT\Node_Modules\file.js");
        assert!(is_internal_path(&path));
        // .GIT (strong) + Node_Modules (strong) = 800, capped at 600.
        assert_eq!(path_penalty(&path), 600);
    }

    #[test]
    fn normalize_basic_titles() {
        assert_eq!(normalize_app_title("Foo"), "foo");
        assert_eq!(normalize_app_title("  Foo  "), "foo");
        assert_eq!(normalize_app_title("FOO"), "foo");
        assert_eq!(normalize_app_title("foo   bar"), "foo bar");
        assert_eq!(normalize_app_title("foo\t\tbar"), "foo bar");
    }

    #[test]
    fn normalize_strips_quotes() {
        assert_eq!(normalize_app_title("\"Foo\""), "foo");
        assert_eq!(normalize_app_title("'Foo'"), "foo");
        assert_eq!(normalize_app_title("\"Foo Bar\""), "foo bar");
    }

    #[test]
    fn normalize_strips_shortcut_suffix() {
        assert_eq!(normalize_app_title("Foo - Shortcut"), "foo");
        assert_eq!(normalize_app_title("Foo - shortcut"), "foo");
        assert_eq!(normalize_app_title("Foo Shortcut"), "foo");
        assert_eq!(normalize_app_title("Foo shortcut"), "foo");
        assert_eq!(normalize_app_title("foo - shortcut"), "foo");
    }

    #[test]
    fn normalize_preserves_distinct_editions() {
        assert_eq!(normalize_app_title("Foo Nightly"), "foo nightly");
        assert_eq!(normalize_app_title("Foo"), "foo");
        assert_ne!(normalize_app_title("Foo Nightly"), normalize_app_title("Foo"));
        assert_eq!(normalize_app_title("Foo Beta"), "foo beta");
        assert_eq!(normalize_app_title("Foo Dev"), "foo dev");
    }

    #[test]
    fn normalize_shortcut_alone_becomes_empty() {
        assert_eq!(normalize_app_title("Shortcut"), "");
        assert_eq!(normalize_app_title("shortcut"), "");
    }

    #[test]
    fn normalize_combined_quote_and_shortcut() {
        assert_eq!(normalize_app_title("\"Foo - Shortcut\""), "foo");
        assert_eq!(normalize_app_title("  \"Foo\"  "), "foo");
    }
}
