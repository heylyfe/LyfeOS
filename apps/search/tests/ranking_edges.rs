//! Integration tests for file-ranking edge cases, exercised through the public
//! API (SearchService + filescan provider, Everything disabled). Each test
//! builds a real temporary directory tree and asserts on the ranked hits.

use std::path::{Path, PathBuf};

use search_core::catalog::CatalogConfig;
use search_core::providers::filescan::FileScanConfig;
use search_core::{
    CancelToken, FileUpdate, ProviderStatus, SearchConfig, SearchRequest, SearchService,
};

fn temp_root(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "lyfe-search-ranking-edges-{tag}-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn touch(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"x").unwrap();
}

fn service(roots: Vec<PathBuf>) -> SearchService {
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
            roots,
            budget: std::time::Duration::from_secs(5),
            ..FileScanConfig::default()
        },
        enable_everything: false,
        enable_file_scan: true,
        file_result_limit: 20,
        storage_feed: None,
        storage_max_age: None,
    };
    SearchService::new(config)
}

fn collect(service: &SearchService, query: &str) -> Vec<search_core::SearchHit> {
    let mut hits = Vec::new();
    let request = SearchRequest::new(query);
    let status = service.search_files(&request, &CancelToken::never(), &mut |update| match update {
        FileUpdate::Hits(mut new_hits) => hits.append(&mut new_hits),
        FileUpdate::Status(_) => {}
        FileUpdate::Done { .. } => {}
    });
    assert_eq!(status, ProviderStatus::Ready, "query {query:?} should complete");
    hits
}

#[test]
fn exact_filename_query_returns_that_file_first() {
    let root = temp_root("exact-first");
    touch(&root.join("notes.txt"));
    touch(&root.join("notes-old-backup.txt"));
    touch(&root.join("unrelated.md"));

    let service = service(vec![root.clone()]);
    let hits = collect(&service, "notes.txt");

    assert!(!hits.is_empty(), "expected at least one hit");
    assert_eq!(
        hits[0].title(),
        "notes.txt",
        "exact filename should rank first, got {:?}",
        hits.iter().map(|h| h.title()).collect::<Vec<_>>()
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn full_path_query_returns_that_file_first() {
    let root = temp_root("full-path");
    let target = root.join("docs/report.txt");
    touch(&target);
    touch(&root.join("other/report.txt"));

    let service = service(vec![root.clone()]);
    let hits = collect(&service, &target.to_string_lossy());

    assert!(!hits.is_empty(), "expected at least one hit");
    assert_eq!(
        hits[0].item.path.as_deref(),
        Some(target.as_path()),
        "full path query should return that exact file first"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn same_name_in_different_roots_has_distinct_ids() {
    let root_a = temp_root("dupe-a");
    let root_b = temp_root("dupe-b");
    touch(&root_a.join("shared.txt"));
    touch(&root_b.join("shared.txt"));

    let service = service(vec![root_a.clone(), root_b.clone()]);
    let hits = collect(&service, "shared.txt");

    assert_eq!(
        hits.len(),
        2,
        "both files should appear, got {:?}",
        hits.iter().map(|h| h.title()).collect::<Vec<_>>()
    );

    let ids: std::collections::HashSet<&str> =
        hits.iter().map(|h| h.item.id.as_str()).collect();
    assert_eq!(ids.len(), 2, "ids must be distinct: {:?}", ids);

    // Filescan hits carry the path in the action (item.path is None); the id
    // embeds the lowercased full path, so distinct ids imply distinct paths.
    let action_paths: std::collections::HashSet<String> = hits
        .iter()
        .map(|h| h.item.action.target().to_lowercase())
        .collect();
    assert_eq!(
        action_paths.len(),
        2,
        "action paths must be distinct: {:?}",
        action_paths
    );

    let _ = std::fs::remove_dir_all(&root_a);
    let _ = std::fs::remove_dir_all(&root_b);
}

#[test]
fn internal_cache_path_is_downranked_not_hidden() {
    let root = temp_root("internal");
    touch(&root.join("documents/needle.txt"));
    // .t3 and worktrees are strong-penalty components in rank.rs but are not
    // in filescan's SKIP_DIRS, so the scanner walks them and the ranker
    // downranks the result without hiding it.
    touch(&root.join(".t3/worktrees/needle.txt"));

    let service = service(vec![root.clone()]);
    let hits = collect(&service, "needle.txt");

    assert_eq!(
        hits.len(),
        2,
        "both hits should survive, got {:?}",
        hits.iter().map(|h| h.title()).collect::<Vec<_>>()
    );

    let normal = hits
        .iter()
        .find(|h| h.item.subtitle.contains("documents"))
        .expect("normal-path hit missing");
    let internal = hits
        .iter()
        .find(|h| h.item.subtitle.contains(".t3"))
        .expect("internal-path hit missing");

    assert!(
        internal.score < normal.score,
        "internal score {} should be below normal score {}",
        internal.score,
        normal.score
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn mixed_case_query_matches() {
    let root = temp_root("mixed-case");
    touch(&root.join("Report.Final.TXT"));

    let service = service(vec![root.clone()]);

    // Lowercase query against mixed-case filename.
    let hits = collect(&service, "report.final.txt");
    assert!(
        hits.iter().any(|h| h.title() == "Report.Final.TXT"),
        "lowercase query should match mixed-case file, got {:?}",
        hits.iter().map(|h| h.title()).collect::<Vec<_>>()
    );

    // Uppercase query against the same file.
    let hits = collect(&service, "REPORT.FINAL.TXT");
    assert!(
        hits.iter().any(|h| h.title() == "Report.Final.TXT"),
        "uppercase query should match mixed-case file, got {:?}",
        hits.iter().map(|h| h.title()).collect::<Vec<_>>()
    );

    let _ = std::fs::remove_dir_all(&root);
}
