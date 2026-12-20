//! Path-first results: when the query looks like a path, complete it from the
//! filesystem instead of fuzzy-searching. Cheap (one directory listing), fully
//! synchronous and capped.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::model::{Action, SearchHit, SearchItem, Source};
use crate::query::Query;

const MAX_ENTRIES_READ: usize = 800;

/// Expand `%VAR%` references using the process environment. Unknown variables
/// are left untouched.
pub fn expand_env(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let name = &after[..end];
                match env::var(name) {
                    Ok(value) if !name.is_empty() => out.push_str(&value),
                    _ => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                return out;
            }
        }
    }
    out.push_str(rest);
    out
}

fn push_hit(hits: &mut Vec<SearchHit>, path: PathBuf, is_dir: bool, score: i64, ranges: Vec<std::ops::Range<u32>>) {
    let title = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| path.display().to_string());
    let parent = path
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let source = if is_dir { Source::Folder } else { Source::File };
    hits.push(SearchHit {
        score,
        ranges,
        item: SearchItem::new(
            format!("file:{}", path.to_string_lossy().to_ascii_lowercase()),
            title,
            parent,
            source,
            Action::OpenPath(path.clone()),
        )
        .with_path(Some(path)),
    });
}

fn prefix_ranges(fragment: &str, name: &str) -> Vec<std::ops::Range<u32>> {
    if fragment.is_empty() {
        return Vec::new();
    }
    let lower_name = name.to_lowercase();
    let lower_fragment = fragment.to_lowercase();
    match lower_name.find(&lower_fragment) {
        Some(byte_start) => {
            let char_start = lower_name[..byte_start].chars().count() as u32;
            let len = lower_fragment.chars().count() as u32;
            vec![char_start..char_start + len]
        }
        None => Vec::new(),
    }
}

/// Complete a path-like query. Returns at most `limit` hits, directories first.
pub fn search_path(query: &Query, limit: usize) -> Vec<SearchHit> {
    if limit == 0 {
        return Vec::new();
    }
    let expanded = expand_env(query.path_candidate());
    let expanded = expanded.trim().trim_matches('"');
    if expanded.is_empty() {
        return Vec::new();
    }
    let raw_path = Path::new(expanded);
    let mut hits = Vec::new();

    if raw_path.exists() {
        let is_dir = raw_path.is_dir();
        push_hit(&mut hits, raw_path.to_path_buf(), is_dir, 2000, Vec::new());
        if is_dir && hits.len() < limit {
            list_children(raw_path, "", limit - hits.len(), &mut hits);
        }
        return hits;
    }

    let (parent, fragment) = split_parent(expanded);
    let Some(parent) = parent else {
        return hits;
    };
    if !parent.is_dir() {
        return hits;
    }
    list_children(&parent, &fragment, limit, &mut hits);
    hits
}

fn split_parent(input: &str) -> (Option<PathBuf>, String) {
    let path = Path::new(input);
    let trimmed = input.trim_end_matches(['\\', '/']);
    let ends_with_sep = trimmed.len() != input.len();
    if ends_with_sep {
        return (Some(PathBuf::from(if trimmed.is_empty() { input } else { trimmed })), String::new());
    }
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => {
            let parent = if parent.as_os_str().is_empty() {
                PathBuf::from(".")
            } else {
                parent.to_path_buf()
            };
            (Some(parent), name.to_string_lossy().to_string())
        }
        _ => (None, String::new()),
    }
}

fn list_children(dir: &Path, fragment: &str, limit: usize, hits: &mut Vec<SearchHit>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut children: Vec<(bool, String, PathBuf)> = Vec::new();
    for entry in entries.flatten().take(MAX_ENTRIES_READ) {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.is_empty() || !fragment_matches(&name, fragment) {
            continue;
        }
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        children.push((is_dir, name, path));
        if children.len() >= limit * 8 {
            break;
        }
    }
    children.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.to_ascii_lowercase().cmp(&b.1.to_ascii_lowercase()))
    });
    for (rank, (is_dir, name, path)) in children.into_iter().enumerate() {
        if hits.len() >= limit {
            break;
        }
        let ranges = prefix_ranges(fragment, &name);
        let score = if fragment.is_empty() {
            1000 - rank as i64
        } else if name.to_lowercase().starts_with(&fragment.to_lowercase()) {
            1500 - rank as i64
        } else {
            900 - rank as i64
        };
        push_hit(hits, path, is_dir, score, ranges);
    }
}

fn fragment_matches(name: &str, fragment: &str) -> bool {
    if fragment.is_empty() {
        return true;
    }
    name.to_lowercase().contains(&fragment.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!(
            "lyfe-search-path-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn expands_known_and_unknown_env_vars() {
        env::set_var("LYFE_SEARCH_TEST_VAR", r"C:\demo");
        assert_eq!(expand_env(r"%LYFE_SEARCH_TEST_VAR%\x"), r"C:\demo\x");
        assert_eq!(expand_env(r"%LYFE_SEARCH_MISSING%\sub"), r"%LYFE_SEARCH_MISSING%\sub");
        assert_eq!(expand_env("plain"), "plain");
        assert_eq!(expand_env("50%"), "50%");
    }

    #[test]
    fn completes_partial_directory() {
        let root = temp_root("partial");
        fs::create_dir_all(root.join("alpha")).unwrap();
        fs::create_dir_all(root.join("alpine")).unwrap();
        fs::write(root.join("beta.txt"), b"x").unwrap();
        let query = Query::parse(&format!(r"{}\al", root.display()));
        let hits = search_path(&query, 10);
        assert!(hits.len() >= 2);
        assert!(hits.iter().all(|h| h.title().to_lowercase().starts_with("al")));
        // Directories sort first.
        assert_eq!(hits[0].source(), Source::Folder);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn existing_directory_lists_children_after_itself() {
        let root = temp_root("existing");
        fs::write(root.join("child.txt"), b"x").unwrap();
        let query = Query::parse(&root.display().to_string());
        let hits = search_path(&query, 10);
        assert_eq!(hits[0].item.path.as_deref(), Some(root.as_path()));
        assert!(hits.iter().any(|h| h.title() == "child.txt"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_parent_returns_nothing() {
        let query = Query::parse(r"Z:\surely-not-here\file");
        assert!(search_path(&query, 10).is_empty());
    }

    #[test]
    fn trailing_separator_lists_directory() {
        let root = temp_root("trailing");
        fs::write(root.join("inside.md"), b"x").unwrap();
        let mut text = root.display().to_string();
        if !text.ends_with('\\') {
            text.push('\\');
        }
        let hits = search_path(&Query::parse(&text), 10);
        assert!(hits.iter().any(|h| h.title() == "inside.md"));
        let _ = fs::remove_dir_all(&root);
    }
}
