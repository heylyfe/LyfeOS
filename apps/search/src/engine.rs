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

#[derive(Clone, Debug)]
pub struct SearchConfig {
    pub catalog: CatalogConfig,
    pub files: FileScanConfig,
    pub enable_everything: bool,
    pub enable_file_scan: bool,
    pub file_result_limit: usize,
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
        }
    }
}

/// Which backend would answer file queries right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileSourceKind {
    Everything,
    Scan,
    Path,
    Disabled,
}

impl FileSourceKind {
    pub fn label(self) -> &'static str {
        match self {
            FileSourceKind::Everything => "Everything index",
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

/// Normalize a raw query for exact-match comparison: trim, strip one layer of
/// surrounding quotes, lowercase, and unify path separators to backslash.
fn normalize_query(raw: &str) -> String {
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
        let mut kind = self.source(&query);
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
            if let Some(client) = &self.everything {
                match client.query(query.raw(), self.config.file_result_limit as u32, cancel) {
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
                        // Everything disappeared or timed out: fall back to the
                        // bounded scanner instead of failing the whole query.
                        if self.config.enable_file_scan && !self.config.files.roots.is_empty() {
                            kind = FileSourceKind::Scan;
                        } else {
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
        let normalized_query = normalize_query(query.raw());
        let query_last_component = normalized_query
            .rsplit('\\')
            .next()
            .unwrap_or(&normalized_query)
            .to_string();
        let query_extension = std::path::Path::new(&query_last_component)
            .extension()
            .map(|ext| ext.to_string_lossy().to_lowercase());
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
            let mut boost = 0i64;
            let full_path_normalized = file
                .path
                .to_string_lossy()
                .to_lowercase()
                .replace('/', "\\");
            let name_lower = name.to_lowercase();
            if full_path_normalized == normalized_query {
                boost = boost.saturating_add(900);
            }
            if name_lower == normalized_query || name_lower == query_last_component {
                boost = boost.saturating_add(700);
            }
            let stem_lower = file
                .path
                .file_stem()
                .map(|s| s.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if !normalized_query.is_empty() && stem_lower == normalized_query {
                boost = boost.saturating_add(500);
            }
            if let (Some(qext), Some(fext)) = (
                &query_extension,
                file.path
                    .extension()
                    .map(|e| e.to_string_lossy().to_lowercase()),
            ) {
                if qext == &fext {
                    boost = boost.saturating_add(250);
                }
            }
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
    catalog: Catalog,
    config: SearchConfig,
    files: FileSearcher,
}

impl SearchService {
    pub fn new(config: SearchConfig) -> Self {
        let catalog = Catalog::load(config.catalog.clone());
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
        &self.catalog
    }

    pub fn catalog_mut(&mut self) -> &mut Catalog {
        &mut self.catalog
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
        self.catalog.search(&query, request.sources, request.limit)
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
        self.catalog.record_activation(hit);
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
