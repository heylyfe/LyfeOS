//! Orchestration: local catalog results first, then file results from the
//! best available source (Everything if running, bounded scan otherwise).
//!
//! [`SearchService`] is the narrow typed API a future assistant can call:
//! build a [`SearchRequest`], call [`SearchService::search_local`] and
//! [`FileSearcher::search`] with a [`CancelToken`], then
//! [`SearchService::activate`] the chosen hit. No UI types cross this boundary.
//!
//! [`FileSearcher`] is `Clone + Send`: the UI moves a copy into a worker thread
//! while the catalog stays on the UI thread.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use crate::cancel::CancelToken;
use crate::catalog::{default_file_roots, Catalog, CatalogConfig};
use crate::matcher::Matcher;
use crate::model::{Action, FileHit, ProviderStatus, SearchHit, SearchItem, SearchRequest, Source};
use crate::providers::everything::{EverythingClient, EverythingError};
use crate::providers::filescan::{self, FileScanConfig};
use crate::providers::path;
use crate::query::Query;
use crate::storage_feed::{StorageFeed, StorageFeedError};

#[derive(Clone, Debug)]
pub struct SearchConfig {
    pub catalog: CatalogConfig,
    pub files: FileScanConfig,
    pub enable_everything: bool,
    pub enable_file_scan: bool,
    pub file_result_limit: usize,
    /// Optional versioned read-only feed exported from Explorer's storage
    /// snapshot. Search streams it and persists nothing.
    pub storage_feed: Option<PathBuf>,
    /// Reject feeds older than this (None = no age check).
    pub storage_max_age: Option<std::time::Duration>,
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            catalog: CatalogConfig::default(),
            files: FileScanConfig {
                roots: default_file_roots(),
                ..FileScanConfig::default()
            },
            enable_everything: true,
            enable_file_scan: true,
            file_result_limit: 40,
            storage_feed: None,
            storage_max_age: Some(std::time::Duration::from_secs(24 * 3600)),
        }
    }
}

/// Which backend would answer file queries right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileSourceKind {
    Everything,
    Storage,
    Scan,
    Path,
    Disabled,
}

impl FileSourceKind {
    pub fn label(self) -> &'static str {
        match self {
            FileSourceKind::Everything => "Everything index",
            FileSourceKind::Storage => "storage snapshot",
            FileSourceKind::Scan => "quick scan",
            FileSourceKind::Path => "path",
            FileSourceKind::Disabled => "off",
        }
    }
}

/// Streamed file-provider updates. The UI posts these to its own thread.
#[derive(Clone, Debug)]
pub enum FileUpdate {
    Hits(Vec<SearchHit>),
    Status(ProviderStatus),
    Done {
        status: ProviderStatus,
        scanned: usize,
        elapsed_ms: u64,
        source: FileSourceKind,
    },
}

/// The file half of the search, detached from the catalog so it can run on a
/// worker thread. Everything IPC is shared through an `Arc`.
#[derive(Clone)]
pub struct FileSearcher {
    config: SearchConfig,
    everything: Option<Arc<EverythingClient>>,
}

impl FileSearcher {
    pub fn new(config: SearchConfig, everything: Option<Arc<EverythingClient>>) -> Self {
        Self { config, everything }
    }

    pub fn with_everything(mut self, client: Option<Arc<EverythingClient>>) -> Self {
        self.everything = client;
        self
    }

    pub fn everything(&self) -> Option<&Arc<EverythingClient>> {
        self.everything.as_ref()
    }

    pub fn is_everything_available(&self) -> bool {
        self.config.enable_everything
            && self
                .everything
                .as_ref()
                .map(|client| client.available())
                .unwrap_or(false)
    }

    /// Which backend a query will use, decided before any work starts.
    pub fn source(&self, query: &Query) -> FileSourceKind {
        if query.is_empty() {
            return FileSourceKind::Disabled;
        }
        if query.is_path_hint() {
            return FileSourceKind::Path;
        }
        if self.is_everything_available() {
            return FileSourceKind::Everything;
        }
        self.after_everything()
    }

    fn after_everything(&self) -> FileSourceKind {
        if self.config.storage_feed.is_some() {
            return FileSourceKind::Storage;
        }
        if self.config.enable_file_scan && !self.config.files.roots.is_empty() {
            FileSourceKind::Scan
        } else {
            FileSourceKind::Disabled
        }
    }

    /// Stream file results. Safe to call from a worker thread; `sink` runs on
    /// that thread. Cancellation is checked by every provider.
    pub fn search(
        &self,
        request: &SearchRequest,
        cancel: &CancelToken,
        sink: &mut dyn FnMut(FileUpdate),
    ) -> ProviderStatus {
        let query = Query::parse(&request.query);
        self.search_from(self.source(&query), &query, request, cancel, sink, || {
            self.everything.as_ref().ok_or(EverythingError::NotAvailable)?
                .query(query.raw(), self.config.file_result_limit as u32, cancel)
        })
    }

    fn search_from(
        &self,
        mut kind: FileSourceKind,
        query: &Query,
        request: &SearchRequest,
        cancel: &CancelToken,
        sink: &mut dyn FnMut(FileUpdate),
        everything: impl FnOnce() -> Result<Vec<FileHit>, EverythingError>,
    ) -> ProviderStatus {
        if !request.sources.contains(Source::File) {
            let status = ProviderStatus::Disabled;
            sink(FileUpdate::Done {
                status,
                scanned: 0,
                elapsed_ms: 0,
                source: FileSourceKind::Disabled,
            });
            return status;
        }
        if kind == FileSourceKind::Disabled {
            sink(FileUpdate::Done {
                status: ProviderStatus::Disabled,
                scanned: 0,
                elapsed_ms: 0,
                source: kind,
            });
            return ProviderStatus::Disabled;
        }

        let started = Instant::now();
        sink(FileUpdate::Status(ProviderStatus::Scanning));

        if kind == FileSourceKind::Everything {
            match everything() {
                Ok(files) => {
                    sink(FileUpdate::Hits(self.rank_files(files, &query)));
                    let elapsed_ms = started.elapsed().as_millis() as u64;
                    sink(FileUpdate::Done {
                        status: ProviderStatus::Ready,
                        scanned: 0,
                        elapsed_ms,
                        source: kind,
                    });
                    return ProviderStatus::Ready;
                }
                Err(EverythingError::Cancelled) => {
                    let status = ProviderStatus::Partial;
                    sink(FileUpdate::Done {
                        status,
                        scanned: 0,
                        elapsed_ms: started.elapsed().as_millis() as u64,
                        source: kind,
                    });
                    return status;
                }
                Err(_error) => {
                    kind = self.after_everything();
                    if kind == FileSourceKind::Disabled {
                        let status = ProviderStatus::Unavailable;
                        sink(FileUpdate::Done {
                            status,
                            scanned: 0,
                            elapsed_ms: started.elapsed().as_millis() as u64,
                            source: kind,
                        });
                        return status;
                    }
                }
            }
        }

        if kind == FileSourceKind::Storage {
            if let Some(feed_path) = &self.config.storage_feed {
                match StorageFeed::open_cancellable(feed_path, self.config.storage_max_age, cancel)
                    .and_then(|feed| feed.search(&query, self.config.file_result_limit, cancel)) {
                        Ok(outcome) if outcome.scanned > 0 && outcome.skipped == 0 => {
                            sink(FileUpdate::Hits(outcome.hits));
                            let elapsed_ms = started.elapsed().as_millis() as u64;
                            sink(FileUpdate::Done {
                                status: ProviderStatus::Ready,
                                scanned: outcome.scanned as usize,
                                elapsed_ms,
                                source: FileSourceKind::Storage,
                            });
                            return ProviderStatus::Ready;
                        }
                        Err(StorageFeedError::Cancelled) => {
                            let status = ProviderStatus::Partial;
                            sink(FileUpdate::Done {
                                status,
                                scanned: 0,
                                elapsed_ms: started.elapsed().as_millis() as u64,
                                source: FileSourceKind::Storage,
                            });
                            return status;
                        }
                        _ => {}
                }
            }
            // Missing/stale/unreadable/unsupported feed: keep the fallback.
            if self.config.enable_file_scan && !self.config.files.roots.is_empty() {
                kind = FileSourceKind::Scan;
            } else {
                let status = ProviderStatus::Unavailable;
                sink(FileUpdate::Done {
                    status,
                    scanned: 0,
                    elapsed_ms: started.elapsed().as_millis() as u64,
                    source: FileSourceKind::Storage,
                });
                return status;
            }
        }

        if kind == FileSourceKind::Path {
            let hits = path::search_path(&query, self.config.file_result_limit);
            sink(FileUpdate::Hits(hits));
            sink(FileUpdate::Done {
                status: ProviderStatus::Ready,
                scanned: 0,
                elapsed_ms: started.elapsed().as_millis() as u64,
                source: kind,
            });
            return ProviderStatus::Ready;
        }

        if kind == FileSourceKind::Scan {
            let outcome = filescan::scan(&self.config.files, &query, cancel);
            sink(FileUpdate::Hits(outcome.hits));
            sink(FileUpdate::Done {
                status: outcome.status,
                scanned: outcome.scanned,
                elapsed_ms: outcome.elapsed.as_millis() as u64,
                source: kind,
            });
            return outcome.status;
        }

        ProviderStatus::Disabled
    }

    /// Convert index hits into ranked launcher hits. Entries that matched only
    /// through Everything's own syntax still appear, with a modest base score.
    fn rank_files(&self, files: Vec<FileHit>, query: &Query) -> Vec<SearchHit> {
        let tokens = query.local_tokens();
        let matcher = Matcher::new(&tokens);
        let mut seen = std::collections::HashSet::new();
        let mut hits: Vec<SearchHit> = Vec::new();
        for file in files {
            let key = file.path.to_string_lossy().to_ascii_lowercase();
            let id = format!("file:{key}");
            if !seen.insert(key) {
                continue;
            }
            let name = file
                .path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| file.path.display().to_string());
            let parent = file
                .path
                .parent()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            let subtitle = if file.is_dir {
                format!("Folder · {parent}")
            } else if file.size > 0 {
                format!("{} · {parent}", crate::model::format_size(file.size))
            } else {
                parent
            };
            let matched = matcher.score_multi(&name, &[&subtitle]);
            let (base_score, ranges) = match matched {
                Some(m) => (m.score, m.ranges),
                None => (120, Vec::new()),
            };
            // Exact-match boosts: an explicit exact hit should outrank a merely
            // fuzzy one, even when the fuzzy matcher scored the other higher.
            let boost = crate::rank::exact_match_boost(&file.path, &name, query.raw());
            let score = base_score
                .saturating_add(boost)
                .saturating_sub(crate::rank::path_penalty(&file.path));
            let item = SearchItem::new(
                id,
                name,
                subtitle,
                if file.is_dir { Source::Folder } else { Source::File },
                Action::OpenPath(file.path.clone()),
            )
            .with_path(Some(file.path.clone()))
            .with_keywords(vec!["file".into()]);
            hits.push(SearchHit {
                score,
                ranges,
                item,
            });
        }
        hits.sort_by(|a, b| {
            b.score.cmp(&a.score).then_with(|| {
                a.item
                    .title
                    .to_ascii_lowercase()
                    .cmp(&b.item.title.to_ascii_lowercase())
            })
        });
        hits.truncate(self.config.file_result_limit);
        hits
    }

    pub fn roots(&self) -> &[PathBuf] {
        &self.config.files.roots
    }
}

pub struct SearchService {
    catalog: std::sync::OnceLock<Catalog>,
    config: SearchConfig,
    files: FileSearcher,
}

impl SearchService {
    pub fn new(config: SearchConfig) -> Self {
        let service = Self::deferred(config);
        service.catalog();
        service
    }

    /// Hidden launchers need no catalog until the first interaction.
    pub fn deferred(config: SearchConfig) -> Self {
        let catalog = std::sync::OnceLock::new();
        let files = FileSearcher::new(config.clone(), None);
        Self {
            catalog,
            config,
            files,
        }
    }

    pub fn with_everything(mut self, client: Option<Arc<EverythingClient>>) -> Self {
        self.files = self.files.with_everything(client);
        self
    }

    /// Attach or replace the Everything client after construction (the UI
    /// connects lazily once Everything is actually running).
    pub fn set_everything(&mut self, client: Option<Arc<EverythingClient>>) {
        self.files = self.files.clone().with_everything(client);
    }

    pub fn catalog(&self) -> &Catalog {
        self.catalog.get_or_init(|| Catalog::load(self.config.catalog.clone()))
    }

    /// Without history there are no pending edits to retain across sessions.
    pub fn release_untracked_catalog(&mut self) {
        if !self.config.catalog.include_history {
            self.catalog.take();
        }
    }

    pub fn catalog_mut(&mut self) -> &mut Catalog {
        self.catalog();
        self.catalog.get_mut().expect("initialized above")
    }

    pub fn config(&self) -> &SearchConfig {
        &self.config
    }

    /// A `Send` copy for a worker thread.
    pub fn file_searcher(&self) -> FileSearcher {
        self.files.clone()
    }

    pub fn is_everything_available(&self) -> bool {
        self.files.is_everything_available()
    }

    pub fn file_source(&self, query: &Query) -> FileSourceKind {
        self.files.source(query)
    }

    /// Fast, synchronous portion: apps, settings and recent items.
    pub fn search_local(&self, request: &SearchRequest) -> Vec<SearchHit> {
        let query = Query::parse(&request.query);
        self.catalog().search(&query, request.sources, request.limit)
    }

    /// Slow portion, kept for callers that do not need their own worker.
    pub fn search_files(
        &self,
        request: &SearchRequest,
        cancel: &CancelToken,
        sink: &mut dyn FnMut(FileUpdate),
    ) -> ProviderStatus {
        self.files.search(request, cancel, sink)
    }

    /// Record the launch and hand back the action to execute. The UI decides
    /// when to actually run it (and tests use `--dry-run`).
    pub fn activate(&mut self, hit: &SearchHit) -> Action {
        self.catalog_mut().record_activation(hit);
        hit.item.action.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SourceMask;

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "lyfe-search-engine-{tag}-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn service(root: &PathBuf) -> SearchService {
        let config = SearchConfig {
            catalog: CatalogConfig {
                app_roots: vec![root.clone()],
                path_dirs: Vec::new(),
                recent_dir: None,
                history_path: None,
                include_path_apps: false,
                include_recent: false,
                include_history: true,
                recent_limit: 0,
            },
            files: FileScanConfig {
                roots: vec![root.clone()],
                budget: std::time::Duration::from_secs(5),
                ..FileScanConfig::default()
            },
            enable_everything: false,
            enable_file_scan: true,
            file_result_limit: 10,
            storage_feed: None,
            storage_max_age: None,
        };
        SearchService::new(config)
    }

    fn collect(
        service: &SearchService,
        request: &SearchRequest,
    ) -> (Vec<SearchHit>, ProviderStatus, FileSourceKind) {
        let mut hits = Vec::new();
        let mut status = ProviderStatus::Idle;
        let mut source = FileSourceKind::Disabled;
        let outcome = service.search_files(request, &CancelToken::never(), &mut |update| match update {
            FileUpdate::Hits(mut new_hits) => hits.append(&mut new_hits),
            FileUpdate::Status(_) => {}
            FileUpdate::Done {
                status: s, source: k, ..
            } => {
                status = s;
                source = k;
            }
        });
        assert_eq!(outcome, status);
        (hits, status, source)
    }

    #[test]
    fn local_search_finds_apps_and_settings() {
        let root = temp_root("local");
        std::fs::write(root.join("Chrome.lnk"), b"x").unwrap();
        let service = service(&root);
        let hits = service.search_local(&SearchRequest::new("chrome"));
        assert_eq!(hits[0].source(), Source::App);
        let hits = service.search_local(&SearchRequest::new("display"));
        assert!(hits.iter().any(|h| h.source() == Source::Setting));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn file_search_scans_when_everything_is_absent() {
        let root = temp_root("files");
        std::fs::write(root.join("needle-report.txt"), b"x").unwrap();
        let service = service(&root);
        let (hits, status, source) = collect(&service, &SearchRequest::new("needle"));
        assert_eq!(source, FileSourceKind::Scan);
        assert_eq!(status, ProviderStatus::Ready);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title(), "needle-report.txt");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn path_hint_uses_path_provider() {
        let root = temp_root("path");
        std::fs::create_dir_all(root.join("alpha")).unwrap();
        let service = service(&root);
        let request = SearchRequest::new(format!(r"{}\al", root.display()));
        let (hits, status, source) = collect(&service, &request);
        assert_eq!(source, FileSourceKind::Path);
        assert_eq!(status, ProviderStatus::Ready);
        assert!(hits.iter().any(|h| h.title() == "alpha"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn empty_query_does_no_file_work() {
        let service = service(&PathBuf::from("."));
        let (hits, status, source) = collect(&service, &SearchRequest::new(""));
        assert!(hits.is_empty());
        assert_eq!(status, ProviderStatus::Disabled);
        assert_eq!(source, FileSourceKind::Disabled);
    }

    #[test]
    fn source_mask_can_disable_files() {
        let root = temp_root("mask");
        std::fs::write(root.join("thing.txt"), b"x").unwrap();
        let service = service(&root);
        let request = SearchRequest::new("thing").with_sources(SourceMask::APPS);
        let (hits, status, _) = collect(&service, &request);
        assert!(hits.is_empty());
        assert_eq!(status, ProviderStatus::Disabled);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn activation_records_history_and_returns_action() {
        let root = temp_root("activate");
        std::fs::write(root.join("Terminal.lnk"), b"x").unwrap();
        let mut service = service(&root);
        let hit = service
            .search_local(&SearchRequest::new("terminal"))
            .into_iter()
            .next()
            .unwrap();
        let Action::OpenPath(path) = service.activate(&hit) else {
            panic!("expected path action")
        };
        assert!(path.ends_with("Terminal.lnk"));
        assert!(service.catalog().history.boost(&hit.item.id) > 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn file_source_selection_is_explicit() {
        let root = temp_root("source");
        let service = service(&root);
        assert_eq!(service.file_source(&Query::parse("abc")), FileSourceKind::Scan);
        assert_eq!(
            service.file_source(&Query::parse(r"C:\x")),
            FileSourceKind::Path
        );
        assert_eq!(service.file_source(&Query::parse("")), FileSourceKind::Disabled);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn file_searcher_is_send_and_cloneable() {
        fn assert_send<T: Send + Clone>() {}
        assert_send::<FileSearcher>();
    }

    fn unix_now() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
    }

    fn storage_service(root: &PathBuf, feed: PathBuf, max_age: Option<std::time::Duration>) -> SearchService {
        let config = SearchConfig {
            catalog: CatalogConfig {
                app_roots: Vec::new(),
                path_dirs: Vec::new(),
                recent_dir: None,
                history_path: None,
                include_path_apps: false,
                include_recent: false,
                include_history: true,
                recent_limit: 0,
            },
            files: FileScanConfig {
                roots: vec![root.clone()],
                budget: std::time::Duration::from_secs(5),
                ..FileScanConfig::default()
            },
            enable_everything: false,
            enable_file_scan: true,
            file_result_limit: 10,
            storage_feed: Some(feed),
            storage_max_age: max_age,
        };
        SearchService::new(config)
    }

    #[test]
    fn idle_release_keeps_history_and_reloads_untracked_apps() {
        let root = temp_root("idle");
        let mut config = service(&root).config().clone();
        let mut tracked = SearchService::deferred(config.clone());
        tracked.catalog_mut().record_query("recorded");
        tracked.release_untracked_catalog();
        assert_eq!(tracked.catalog().history.query_len(), 1);

        config.catalog.include_history = false;
        let mut untracked = SearchService::deferred(config);
        untracked.catalog();
        untracked.release_untracked_catalog();
        assert!(untracked.catalog.get().is_none());
        std::fs::write(root.join("NewLauncher.lnk"), b"fixture").unwrap();
        assert!(!untracked.search_local(&SearchRequest::new("NewLauncher")).is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn deferred_catalog_waits_for_local_search() {
        let root = temp_root("deferred");
        let config = service(&root).config().clone();
        let service = SearchService::deferred(config);
        let _ = service.file_searcher();
        assert!(service.catalog.get().is_none());
        let _ = service.search_local(&SearchRequest::new(""));
        assert!(service.catalog.get().is_some());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn storage_feed_is_used_before_scan() {
        let root = temp_root("storage");
        let target = root.join("docs").join("report.pdf");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(&target, b"x").unwrap();
        let feed = root.join("feed.txt");
        std::fs::write(
            &feed,
            format!(
                "LYFE-STORAGE-FEED 1\ngeneration {}\nentry f\t10\t0\t{}\n",
                unix_now(),
                target.display()
            ),
        )
        .unwrap();
        let service = storage_service(&root, feed, Some(std::time::Duration::from_secs(3600)));
        let (hits, status, source) = collect(&service, &SearchRequest::new("report"));
        assert_eq!(source, FileSourceKind::Storage);
        assert_eq!(status, ProviderStatus::Ready);
        assert!(hits.iter().any(|h| h.title() == "report.pdf"));
        assert!(hits[0].item.path.is_some());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn runtime_timeout_uses_storage_and_cancellation_stops() {
        let root = temp_root("timeout");
        let feed = root.join("feed");
        std::fs::write(&feed, "LYFE-STORAGE-FEED 1\nentry f\t1\t0\tC:\\report.txt\n").unwrap();
        let searcher = storage_service(&root, feed, None).file_searcher();
        for (error, expected) in [(EverythingError::Timeout, FileSourceKind::Storage),
            (EverythingError::Cancelled, FileSourceKind::Everything)] {
            let mut done = None;
            searcher.search_from(FileSourceKind::Everything, &Query::parse("report"),
                &SearchRequest::new("report"), &CancelToken::never(), &mut |update| {
                    if let FileUpdate::Done {source, ..} = update { done = Some(source); }
                }, || Err(error));
            assert_eq!(done, Some(expected));
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unusable_feeds_do_not_hide_scan_results() {
        let root = temp_root("incomplete");
        let feed = root.join("feed");
        std::fs::write(root.join("report.txt"), "x").unwrap();
        for body in ["", "entry f\t1\t0\tC:\\valid.txt\nentry broken\n", "generation 18446744073709551615\n"] {
            std::fs::write(&feed, format!("LYFE-STORAGE-FEED 1\n{body}")).unwrap();
            let service = storage_service(&root, feed.clone(), None);
            let (hits, _, source) = collect(&service, &SearchRequest::new("report"));
            assert_eq!(source, FileSourceKind::Scan);
            assert!(hits.iter().any(|h| h.title() == "report.txt"));
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unreadable_feed_falls_back_to_scan() {
        let root = temp_root("unreadable");
        std::fs::write(root.join("report-scan.txt"), b"x").unwrap();
        let service = storage_service(&root, root.clone(), None);
        let (hits, _, source) = collect(&service, &SearchRequest::new("report"));
        assert_eq!(source, FileSourceKind::Scan);
        assert!(hits.iter().any(|h| h.title() == "report-scan.txt"));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn stale_storage_feed_falls_back_to_scan() {
        let root = temp_root("stale");
        std::fs::write(root.join("report-scan.txt"), b"x").unwrap();
        let feed = root.join("feed.txt");
        std::fs::write(
            &feed,
            format!(
                "LYFE-STORAGE-FEED 1\ngeneration {}\nentry f\t10\t0\t{}\n",
                unix_now().saturating_sub(7200),
                root.join("report.pdf").display()
            ),
        )
        .unwrap();
        let service = storage_service(&root, feed, Some(std::time::Duration::from_secs(3600)));
        let (hits, status, source) = collect(&service, &SearchRequest::new("report"));
        assert_eq!(source, FileSourceKind::Scan, "stale snapshot must not be served");
        assert_eq!(status, ProviderStatus::Ready);
        assert!(hits.iter().any(|h| h.title() == "report-scan.txt"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn unsupported_storage_feed_falls_back_to_scan() {
        let root = temp_root("feedversion");
        std::fs::write(root.join("report-scan.txt"), b"x").unwrap();
        let feed = root.join("feed.txt");
        std::fs::write(&feed, "LYFE-STORAGE-FEED 99\nentry f\t10\t0\tC:\\nope.pdf\n").unwrap();
        let service = storage_service(&root, feed, None);
        let (hits, status, source) = collect(&service, &SearchRequest::new("report"));
        assert_eq!(source, FileSourceKind::Scan);
        assert_eq!(status, ProviderStatus::Ready);
        assert!(hits.iter().any(|h| h.title() == "report-scan.txt"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rank_files_downranks_internal_paths() {
        let root = temp_root("rankfiles");
        let service = service(&root);
        let searcher = service.file_searcher();
        let query = Query::parse("needle");

        let normal_path = root.join("documents/needle.txt");
        let internal_path = root.join(".t3/worktrees/needle.txt");

        let files = vec![
            FileHit {
                path: normal_path.clone(),
                is_dir: false,
                size: 0,
                modified: None,
            },
            FileHit {
                path: internal_path.clone(),
                is_dir: false,
                size: 0,
                modified: None,
            },
        ];

        let hits = searcher.rank_files(files, &query);
        assert_eq!(hits.len(), 2, "both hits should survive ranking");

        let normal = hits
            .iter()
            .find(|h| h.item.path.as_ref() == Some(&normal_path))
            .expect("normal hit missing");
        let internal = hits
            .iter()
            .find(|h| h.item.path.as_ref() == Some(&internal_path))
            .expect("internal hit missing");

        assert!(
            internal.score < normal.score,
            "internal score {} should be below normal score {}",
            internal.score,
            normal.score
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    fn hit(path: &std::path::Path) -> FileHit {
        FileHit {
            path: path.to_path_buf(),
            is_dir: false,
            size: 0,
            modified: None,
        }
    }

    #[test]
    fn rank_files_exact_filename_beats_fuzzy() {
        let root = temp_root("exactname");
        let service = service(&root);
        let searcher = service.file_searcher();
        let query = Query::parse("report.txt");

        let exact = root.join("aaa/report.txt");
        let fuzzy = root.join("bbb/report.txt.bak");

        let hits = searcher.rank_files(vec![hit(&fuzzy), hit(&exact)], &query);
        assert_eq!(hits.len(), 2);
        assert_eq!(
            hits[0].item.path.as_ref(),
            Some(&exact),
            "exact filename should rank first, got {:?}",
            hits.iter().map(|h| h.title()).collect::<Vec<_>>()
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rank_files_exact_full_path_boost() {
        let root = temp_root("fullpath");
        let service = service(&root);
        let searcher = service.file_searcher();

        let target = root.join("docs/report.txt");
        let other = root.join("other/report.txt");
        let query = Query::parse(&target.to_string_lossy());

        let hits = searcher.rank_files(vec![hit(&other), hit(&target)], &query);
        assert_eq!(hits.len(), 2);
        assert_eq!(
            hits[0].item.path.as_ref(),
            Some(&target),
            "exact full path should rank first"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rank_files_extension_match_boost() {
        let root = temp_root("extmatch");
        let service = service(&root);
        let searcher = service.file_searcher();
        let query = Query::parse("report.txt");

        let txt = root.join("aaa/report.txt");
        let pdf = root.join("bbb/report.pdf");

        let hits = searcher.rank_files(vec![hit(&pdf), hit(&txt)], &query);
        assert_eq!(hits.len(), 2);
        let txt_hit = hits
            .iter()
            .find(|h| h.item.path.as_ref() == Some(&txt))
            .expect("txt hit missing");
        let pdf_hit = hits
            .iter()
            .find(|h| h.item.path.as_ref() == Some(&pdf))
            .expect("pdf hit missing");
        assert!(
            txt_hit.score > pdf_hit.score,
            "txt ({}) should outscore pdf ({}) on extension match",
            txt_hit.score,
            pdf_hit.score
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rank_files_dedupes_duplicate_paths() {
        let root = temp_root("dedupe");
        let service = service(&root);
        let searcher = service.file_searcher();
        let query = Query::parse("report");

        let path = root.join("docs/report.txt");
        // Same path with different casing — should dedupe to one hit.
        let path_upper = root.join("DOCS/REPORT.TXT");

        let hits = searcher.rank_files(vec![hit(&path), hit(&path_upper)], &query);
        assert_eq!(hits.len(), 1, "duplicate paths should dedupe to one hit");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn rank_files_case_insensitive_exact_match() {
        let root = temp_root("caseins");
        let service = service(&root);
        let searcher = service.file_searcher();

        let path = root.join("docs/report.txt");
        // Query in mixed case should still exact-match the lowercase path.
        let query = Query::parse("REPORT.TXT");

        let hits = searcher.rank_files(vec![hit(&path)], &query);
        assert_eq!(hits.len(), 1);
        // Name "report.txt" equals query "report.txt" case-insensitively: +700.
        // Extension "txt" matches: +250. Stem "report" != "report.txt": no +500.
        // The exact-name + extension boosts should push this well above the
        // 120 fallback baseline.
        assert!(
            hits[0].score > 120,
            "case-insensitive exact match should boost score above fallback, got {}",
            hits[0].score
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
