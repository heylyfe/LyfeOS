//! Bounded, cancellable directory scan used when no file index is available.
//!
//! This is explicitly a fallback, not a second Everything: it never persists
//! anything, runs only while a query is active, shares a work queue between a
//! few workers, and stops on a time/entry/result budget. The returned status
//! says `Partial` whenever the budget cut the walk short.

use std::collections::VecDeque;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use crate::cancel::CancelToken;
use crate::catalog::default_file_roots;
use crate::matcher::Matcher;
use crate::model::{ProviderStatus, SearchHit, Source};
use crate::query::Query;

/// Directories that are almost never useful in a launcher and can dominate a
/// profile walk. Names are compared case-insensitively.
const SKIP_DIRS: &[&str] = &[
    "node_modules",
    ".git",
    ".hg",
    ".svn",
    "target",
    "__pycache__",
    "$recycle.bin",
    "system volume information",
    "windows",
    "winsxs",
    "program files",
    "program files (x86)",
    "programdata",
    "appdata",
    ".cache",
    ".cargo",
    ".rustup",
    "packages",
];

#[derive(Clone, Debug)]
pub struct FileScanConfig {
    pub roots: Vec<PathBuf>,
    pub budget: Duration,
    pub max_entries: usize,
    pub max_results: usize,
    pub workers: usize,
    pub max_depth: usize,
}

impl Default for FileScanConfig {
    fn default() -> Self {
        Self {
            roots: default_file_roots(),
            budget: Duration::from_millis(300),
            max_entries: 150_000,
            max_results: 40,
            workers: 4,
            max_depth: 24,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ScanOutcome {
    pub status: ProviderStatus,
    pub scanned: usize,
    pub elapsed: Duration,
    pub hits: Vec<SearchHit>,
}

struct Queue {
    dirs: VecDeque<(PathBuf, usize)>,
    active: usize,
    done: bool,
}

struct Shared {
    queue: Mutex<Queue>,
    wake: Condvar,
    entries: AtomicUsize,
    results: AtomicUsize,
    stop: AtomicBool,
    hits: Mutex<Vec<SearchHit>>,
}

impl Shared {
    fn stopping(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

/// Run one bounded scan. Blocks the calling thread until workers finish.
pub fn scan(config: &FileScanConfig, query: &Query, cancel: &CancelToken) -> ScanOutcome {
    let start = Instant::now();
    let tokens = query.local_tokens();
    if tokens.is_empty() || config.roots.is_empty() || config.max_results == 0 {
        return ScanOutcome {
            status: ProviderStatus::Ready,
            scanned: 0,
            elapsed: start.elapsed(),
            hits: Vec::new(),
        };
    }
    let matcher = Arc::new(Matcher::new(&tokens));
    let query_raw = query.raw().to_string();

    let mut dirs = VecDeque::new();
    for root in &config.roots {
        if root.is_dir() {
            dirs.push_back((root.clone(), 0));
        }
    }
    if dirs.is_empty() {
        return ScanOutcome {
            status: ProviderStatus::Ready,
            scanned: 0,
            elapsed: start.elapsed(),
            hits: Vec::new(),
        };
    }

    let shared = Arc::new(Shared {
        queue: Mutex::new(Queue {
            dirs,
            active: 0,
            done: false,
        }),
        wake: Condvar::new(),
        entries: AtomicUsize::new(0),
        results: AtomicUsize::new(0),
        stop: AtomicBool::new(false),
        hits: Mutex::new(Vec::new()),
    });

    let workers = config.workers.clamp(1, 16);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            let shared = Arc::clone(&shared);
            let matcher = Arc::clone(&matcher);
            let config = config.clone();
            let cancel = cancel.clone();
            let query_raw = query_raw.clone();
            scope.spawn(move || {
                worker(&shared, &matcher, &config, &cancel, start, &query_raw);
            });
        }
    });

    let mut hits = match shared.hits.lock() {
        Ok(mut hits) => std::mem::take(&mut *hits),
        Err(poisoned) => std::mem::take(&mut *poisoned.into_inner()),
    };
    hits.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.item.title.to_ascii_lowercase().cmp(&b.item.title.to_ascii_lowercase()))
            .then_with(|| a.item.id.cmp(&b.item.id))
    });
    hits.truncate(config.max_results);

    let scanned = shared.entries.load(Ordering::Relaxed);
    let results = shared.results.load(Ordering::Relaxed);
    let status = if cancel.is_cancelled()
        || start.elapsed() >= config.budget
        || scanned >= config.max_entries
        || results >= config.max_results
    {
        ProviderStatus::Partial
    } else {
        ProviderStatus::Ready
    };
    ScanOutcome {
        status,
        scanned,
        elapsed: start.elapsed(),
        hits,
    }
}

fn worker(
    shared: &Shared,
    matcher: &Matcher,
    config: &FileScanConfig,
    cancel: &CancelToken,
    start: Instant,
    query_raw: &str,
) {
    loop {
        if shared.stopping() {
            return;
        }
        let dir = {
            let mut queue = match shared.queue.lock() {
                Ok(queue) => queue,
                Err(poisoned) => poisoned.into_inner(),
            };
            loop {
                if let Some((dir, depth)) = queue.dirs.pop_front() {
                    queue.active += 1;
                    break Some((dir, depth));
                }
                if queue.active == 0 || queue.done {
                    shared.wake.notify_all();
                    return;
                }
                queue = match shared.wake.wait(queue) {
                    Ok(queue) => queue,
                    Err(poisoned) => poisoned.into_inner(),
                };
            }
        };
        let Some((dir, depth)) = dir else {
            return;
        };
        walk_dir(shared, matcher, config, cancel, start, &dir, depth, query_raw);
        let mut queue = match shared.queue.lock() {
            Ok(queue) => queue,
            Err(poisoned) => poisoned.into_inner(),
        };
        queue.active -= 1;
        if queue.active == 0 && queue.dirs.is_empty() {
            queue.done = true;
        }
        shared.wake.notify_all();
    }
}

fn walk_dir(
    shared: &Shared,
    matcher: &Matcher,
    config: &FileScanConfig,
    cancel: &CancelToken,
    start: Instant,
    dir: &PathBuf,
    depth: usize,
    query_raw: &str,
) {
    if cancel.is_cancelled()
        || start.elapsed() >= config.budget
        || shared.entries.load(Ordering::Relaxed) >= config.max_entries
        || shared.results.load(Ordering::Relaxed) >= config.max_results
    {
        shared.stop.store(true, Ordering::Relaxed);
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if shared.stopping() {
            return;
        }
        let count = shared.entries.fetch_add(1, Ordering::Relaxed) + 1;
        if count % 256 == 0
            && (cancel.is_cancelled() || start.elapsed() >= config.budget)
        {
            shared.stop.store(true, Ordering::Relaxed);
            return;
        }
        if count >= config.max_entries {
            shared.stop.store(true, Ordering::Relaxed);
            return;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.is_empty() {
            continue;
        }
        if file_type.is_dir() {
            if depth < config.max_depth && !is_skipped(&path, &name) {
                let mut queue = match shared.queue.lock() {
                    Ok(queue) => queue,
                    Err(poisoned) => poisoned.into_inner(),
                };
                queue.dirs.push_back((path.clone(), depth + 1));
                shared.wake.notify_one();
            }
        }
        let is_dir = file_type.is_dir();
        if let Some(matched) = matcher.score(&name, None) {
            if shared.results.fetch_add(1, Ordering::Relaxed) >= config.max_results {
                shared.stop.store(true, Ordering::Relaxed);
                return;
            }
            let penalty = crate::rank::path_penalty(&path);
            let boost = crate::rank::exact_match_boost(&path, &name, query_raw);
            let score = matched.score.saturating_add(boost).saturating_sub(penalty);
            let hit = SearchHit {
                score,
                ranges: matched.ranges,
                item: crate::model::SearchItem::new(
                    format!("file:{}", path.to_string_lossy().to_ascii_lowercase()),
                    name,
                    dir.display().to_string(),
                    if is_dir { Source::Folder } else { Source::File },
                    crate::model::Action::OpenPath(path.clone()),
                )
                .with_path(Some(path)),
            };
            let mut hits = match shared.hits.lock() {
                Ok(hits) => hits,
                Err(poisoned) => poisoned.into_inner(),
            };
            hits.push(hit);
        }
    }
}

fn is_skipped(path: &PathBuf, name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if SKIP_DIRS.contains(&lower.as_str()) {
        return true;
    }
    // Never follow reparse points (junctions/symlinks) - they can loop.
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if let Ok(metadata) = fs::symlink_metadata(path) {
            if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Action;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "lyfe-search-scan-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn touch(path: &std::path::Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"x").unwrap();
    }

    #[test]
    fn finds_matching_files_and_folders() {
        let root = temp_root("basic");
        touch(&root.join("report-final.pdf"));
        touch(&root.join("notes.txt"));
        touch(&root.join("sub/report-draft.md"));
        fs::create_dir_all(root.join("report-archive")).unwrap();
        let config = FileScanConfig {
            roots: vec![root.clone()],
            budget: Duration::from_secs(5),
            ..FileScanConfig::default()
        };
        let outcome = scan(&config, &Query::parse("report"), &CancelToken::never());
        let titles: Vec<&str> = outcome.hits.iter().map(|h| h.title()).collect();
        assert!(titles.contains(&"report-final.pdf"), "{titles:?}");
        assert!(titles.contains(&"report-draft.md"), "{titles:?}");
        assert!(titles.contains(&"report-archive"), "{titles:?}");
        assert!(!titles.contains(&"notes.txt"));
        assert_eq!(outcome.status, ProviderStatus::Ready);
        assert!(outcome.scanned >= 4);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn skips_noise_directories() {
        let root = temp_root("skip");
        touch(&root.join("node_modules/hidden-needle.txt"));
        touch(&root.join("visible-needle.txt"));
        let config = FileScanConfig {
            roots: vec![root.clone()],
            budget: Duration::from_secs(5),
            ..FileScanConfig::default()
        };
        let outcome = scan(&config, &Query::parse("needle"), &CancelToken::never());
        let titles: Vec<&str> = outcome.hits.iter().map(|h| h.title()).collect();
        assert_eq!(titles, vec!["visible-needle.txt"]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn honours_result_cap() {
        let root = temp_root("cap");
        for i in 0..20 {
            touch(&root.join(format!("match-{i}.txt")));
        }
        let config = FileScanConfig {
            roots: vec![root.clone()],
            budget: Duration::from_secs(5),
            max_results: 5,
            ..FileScanConfig::default()
        };
        let outcome = scan(&config, &Query::parse("match"), &CancelToken::never());
        assert!(outcome.hits.len() <= 5);
        assert_eq!(outcome.status, ProviderStatus::Partial);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn cancellation_stops_quickly() {
        let root = temp_root("cancel");
        for i in 0..200 {
            touch(&root.join(format!("d{i}/match.txt")));
        }
        let source = crate::cancel::CancelSource::new();
        let token = source.token();
        source.cancel();
        let started = Instant::now();
        let config = FileScanConfig {
            roots: vec![root.clone()],
            budget: Duration::from_secs(5),
            ..FileScanConfig::default()
        };
        let outcome = scan(&config, &Query::parse("match"), &token);
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(outcome.hits.is_empty());
        assert_eq!(outcome.status, ProviderStatus::Partial);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn empty_query_returns_nothing() {
        let root = temp_root("empty");
        touch(&root.join("a.txt"));
        let config = FileScanConfig {
            roots: vec![root.clone()],
            ..FileScanConfig::default()
        };
        let outcome = scan(&config, &Query::parse(""), &CancelToken::never());
        assert!(outcome.hits.is_empty());
        assert_eq!(outcome.scanned, 0);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn internal_path_downranked_but_never_filtered() {
        let root = temp_root("downrank");
        // Same filename in a normal folder and inside .t3\worktrees.
        touch(&root.join("documents/needle.txt"));
        touch(&root.join(".t3/worktrees/needle.txt"));
        let config = FileScanConfig {
            roots: vec![root.clone()],
            budget: Duration::from_secs(5),
            ..FileScanConfig::default()
        };
        let outcome = scan(&config, &Query::parse("needle"), &CancelToken::never());
        let titles: Vec<&str> = outcome.hits.iter().map(|h| h.title()).collect();
        // Both are returned — internal paths are downranked, never hidden.
        assert_eq!(outcome.hits.len(), 2, "{titles:?}");
        let normal = outcome
            .hits
            .iter()
            .find(|h| h.item.subtitle.contains("documents"))
            .expect("normal-folder hit missing");
        let internal = outcome
            .hits
            .iter()
            .find(|h| h.item.subtitle.contains(".t3"))
            .expect("internal-path hit missing");
        assert!(
            internal.score < normal.score,
            "internal score {} should be below normal score {}",
            internal.score,
            normal.score
        );
        // An explicit exact-name query still returns the internal-path file.
        let exact = scan(&config, &Query::parse("needle.txt"), &CancelToken::never());
        assert!(
            exact.hits.iter().any(|h| h.item.subtitle.contains(".t3")),
            "exact query should still surface the internal-path file"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn hits_carry_launch_actions_and_ranges() {
        let root = temp_root("action");
        touch(&root.join("alpha-beta.txt"));
        let config = FileScanConfig {
            roots: vec![root.clone()],
            ..FileScanConfig::default()
        };
        let outcome = scan(&config, &Query::parse("beta"), &CancelToken::never());
        let hit = &outcome.hits[0];
        assert!(matches!(hit.item.action, Action::OpenPath(_)));
        assert_eq!(hit.ranges, vec![6..10]);
        let _ = fs::remove_dir_all(&root);
    }
}
