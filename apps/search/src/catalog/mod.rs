//! In-memory catalog of apps, settings and recent items, plus local ranking.
//!
//! Everything here is rebuilt on demand and lives in a few hundred kilobytes;
//! there is no persistent file index and no watcher. File results come from the
//! providers in [`crate::providers`].

pub mod apps;
pub mod settings;

use std::env;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::history::History;
use crate::matcher::{Match, Matcher};
use crate::model::{SearchHit, SearchItem, Source, SourceMask};
use crate::query::Query;

/// How long a discovered app list is reused before a refresh on show.
pub const APP_REFRESH_AGE: Duration = Duration::from_secs(60);

pub fn user_profile() -> Option<PathBuf> {
    env::var_os("USERPROFILE").map(PathBuf::from)
}

pub fn app_data() -> Option<PathBuf> {
    env::var_os("APPDATA").map(PathBuf::from)
}

pub fn local_app_data() -> Option<PathBuf> {
    env::var_os("LOCALAPPDATA").map(PathBuf::from)
}

pub fn program_data() -> Option<PathBuf> {
    env::var_os("ProgramData").map(PathBuf::from)
}

/// `%APPDATA%\LyfeOS\Search` - config and history live here.
pub fn config_dir() -> Option<PathBuf> {
    app_data().map(|base| base.join("LyfeOS").join("Search"))
}

pub fn default_history_path() -> Option<PathBuf> {
    config_dir().map(|dir| dir.join("history.txt"))
}

pub fn default_app_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(program_data) = program_data() {
        roots.push(
            program_data
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }
    if let Some(app_data) = app_data() {
        roots.push(
            app_data
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }
    if let Some(profile) = user_profile() {
        roots.push(profile.join("Desktop"));
    }
    if let Some(public) = env::var_os("PUBLIC").map(PathBuf::from) {
        roots.push(public.join("Desktop"));
    }
    roots
}

pub fn default_path_dirs() -> Vec<PathBuf> {
    match env::var_os("PATH") {
        Some(path) => env::split_paths(&path).filter(|p| !p.as_os_str().is_empty()).collect(),
        None => Vec::new(),
    }
}

fn default_recent_dir() -> Option<PathBuf> {
    app_data().map(|base| base.join("Microsoft").join("Windows").join("Recent"))
}

/// Default roots for the bounded file scanner (shared with the UI config).
pub fn default_file_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let Some(profile) = user_profile() else {
        return roots;
    };
    for name in ["Desktop", "Documents", "Downloads", "Pictures", "Videos", "Music"] {
        roots.push(profile.join(name));
    }
    roots.push(profile.clone());
    roots
}

/// Configuration for the catalog. Every path is injectable for tests.
#[derive(Clone, Debug)]
pub struct CatalogConfig {
    pub app_roots: Vec<PathBuf>,
    pub path_dirs: Vec<PathBuf>,
    pub recent_dir: Option<PathBuf>,
    pub history_path: Option<PathBuf>,
    pub include_path_apps: bool,
    pub include_recent: bool,
    pub recent_limit: usize,
}

impl Default for CatalogConfig {
    fn default() -> Self {
        Self {
            app_roots: default_app_roots(),
            path_dirs: default_path_dirs(),
            recent_dir: default_recent_dir(),
            history_path: env::var_os("LYFE_SEARCH_HISTORY")
                .map(PathBuf::from)
                .or_else(default_history_path),
            include_path_apps: true,
            include_recent: true,
            recent_limit: 24,
        }
    }
}

pub struct Catalog {
    pub apps: Vec<SearchItem>,
    pub settings: Vec<SearchItem>,
    pub recent: Vec<SearchItem>,
    pub history: History,
    config: CatalogConfig,
    last_app_refresh: Option<Instant>,
}

impl Catalog {
    /// Discover apps/settings/recent and load history. Bounded and synchronous;
    /// the measured cost is small enough for startup, see BENCHMARKS.md.
    pub fn load(config: CatalogConfig) -> Self {
        let mut catalog = Self {
            apps: Vec::new(),
            settings: Vec::new(),
            recent: Vec::new(),
            history: History::load(config.history_path.clone()),
            config,
            last_app_refresh: None,
        };
        catalog.settings = settings::items();
        catalog.refresh_apps();
        catalog.refresh_recent();
        catalog
    }

    /// Build without touching the filesystem (tests, or a future sandboxed
    /// caller that supplies its own items).
    pub fn empty() -> Self {
        Self {
            apps: Vec::new(),
            settings: Vec::new(),
            recent: Vec::new(),
            history: History::in_memory(),
            config: CatalogConfig {
                app_roots: Vec::new(),
                path_dirs: Vec::new(),
                recent_dir: None,
                history_path: None,
                include_path_apps: false,
                include_recent: false,
                recent_limit: 0,
            },
            last_app_refresh: None,
        }
    }

    pub fn config(&self) -> &CatalogConfig {
        &self.config
    }

    pub fn refresh_apps(&mut self) {
        self.apps = apps::discover(
            &self.config.app_roots,
            &self.config.path_dirs,
            self.config.include_path_apps,
        );
        self.last_app_refresh = Some(Instant::now());
    }

    pub fn refresh_recent(&mut self) {
        self.recent = if self.config.include_recent {
            match &self.config.recent_dir {
                Some(dir) => apps::discover_recent(dir, self.config.recent_limit),
                None => Vec::new(),
            }
        } else {
            Vec::new()
        };
    }

    /// Refresh the app list if it is stale (called when the launcher is shown).
    pub fn maybe_refresh(&mut self) {
        let stale = self
            .last_app_refresh
            .map(|t| t.elapsed() >= APP_REFRESH_AGE)
            .unwrap_or(true);
        if stale {
            self.refresh_apps();
            self.refresh_recent();
        }
    }

    pub fn counts(&self) -> (usize, usize, usize) {
        (self.apps.len(), self.settings.len(), self.recent.len())
    }

    /// Search the in-memory catalog. Empty queries return recents.
    pub fn search(&self, query: &Query, mask: SourceMask, limit: usize) -> Vec<SearchHit> {
        if query.is_empty() {
            return self.recent_hits(limit);
        }
        let tokens = query.local_tokens();
        if tokens.is_empty() || mask.is_empty() {
            return Vec::new();
        }
        let matcher = Matcher::new(&tokens);
        let mut hits = Vec::new();
        if mask.contains(Source::App) {
            for item in &self.apps {
                self.push_match(&matcher, &tokens, item, 240, &mut hits);
            }
        }
        if mask.contains(Source::Setting) {
            for item in &self.settings {
                self.push_match(&matcher, &tokens, item, 160, &mut hits);
            }
        }
        if mask.contains(Source::File) {
            for item in &self.recent {
                self.push_match(&matcher, &tokens, item, 60, &mut hits);
            }
        }
        rank(hits, limit)
    }

    /// Recents shown for an empty query: launch history first, then the shell's
    /// recent documents so a fresh profile is not empty.
    pub fn recent_hits(&self, limit: usize) -> Vec<SearchHit> {
        let mut items = self.history.recent(limit);
        if items.is_empty() {
            items = self.recent.iter().take(limit).cloned().collect();
        }
        items
            .into_iter()
            .enumerate()
            .map(|(index, item)| SearchHit {
                score: 1000 - index as i64,
                ranges: Vec::new(),
                item,
            })
            .collect()
    }

    fn push_match(
        &self,
        matcher: &Matcher,
        tokens: &[String],
        item: &SearchItem,
        weight: i64,
        hits: &mut Vec<SearchHit>,
    ) {
        let secondary: Vec<&str> = std::iter::once(item.subtitle.as_str())
            .chain(item.keywords.iter().map(String::as_str))
            .collect();
        if let Some(Match { score, ranges }) = matcher.score_multi(&item.title, &secondary) {
            hits.push(SearchHit {
                score: score + weight + keyword_bonus(item, tokens) + self.history.boost(&item.id),
                ranges,
                item: item.clone(),
            });
        }
    }

    /// Record an activation and persist history (best effort).
    pub fn record_activation(&mut self, hit: &SearchHit) {
        self.history.record(&hit.item);
        if let Err(error) = self.history.save() {
            // History is a convenience; never fail the launch over it.
            eprintln!("history save failed: {error}");
        }
    }
}

/// Sort by score, drop duplicate ids, truncate.
pub fn rank(mut hits: Vec<SearchHit>, limit: usize) -> Vec<SearchHit> {
    hits.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| source_order(a.source()).cmp(&source_order(b.source())))
            .then_with(|| a.item.title.cmp(&b.item.title))
            .then_with(|| a.item.id.cmp(&b.item.id))
    });
    let mut seen = std::collections::HashSet::new();
    hits.retain(|hit| seen.insert(hit.item.id.clone()));
    hits.truncate(limit);
    hits
}

fn source_order(source: Source) -> u8 {
    match source {
        Source::App => 0,
        Source::Setting => 1,
        Source::Folder => 2,
        Source::File => 3,
    }
}

/// Explicit aliases (e.g. `wifi` for Wi-Fi) should outrank an accidental
/// fuzzy match elsewhere. Capped so it cannot drown out a much better title.
fn keyword_bonus(item: &SearchItem, tokens: &[String]) -> i64 {
    let mut bonus = 0i64;
    for token in tokens {
        for keyword in &item.keywords {
            if keyword.eq_ignore_ascii_case(token) {
                bonus += 260;
            } else if keyword.starts_with(token.as_str()) {
                bonus += 120;
            }
        }
    }
    bonus.min(480)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("lyfe-search-catalog-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn catalog_with(root: &PathBuf) -> Catalog {
        let config = CatalogConfig {
            app_roots: vec![root.clone()],
            path_dirs: Vec::new(),
            recent_dir: None,
            history_path: None,
            include_path_apps: false,
            include_recent: false,
            recent_limit: 0,
        };
        Catalog::load(config)
    }

    #[test]
    fn settings_are_searchable_and_aliases_work() {
        let catalog = Catalog::empty_with_settings();
        let hits = catalog.search(&Query::parse("wifi"), SourceMask::ALL, 5);
        assert!(!hits.is_empty());
        assert!(hits[0].title().to_lowercase().contains("wi-fi") || hits[0].title() == "Wi-Fi");
        let hits = catalog.search(&Query::parse("dark mode"), SourceMask::ALL, 5);
        assert!(hits.iter().any(|h| h.title() == "Colors"));
    }

    #[test]
    fn apps_are_ranked_above_settings_for_equal_text() {
        let root = temp_dir("rank");
        std::fs::write(root.join("Display.lnk"), b"x").unwrap();
        let catalog = catalog_with(&root);
        let hits = catalog.search(&Query::parse("display"), SourceMask::ALL, 10);
        assert!(hits.len() >= 2);
        assert_eq!(hits[0].source(), Source::App);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn source_mask_filters_results() {
        let catalog = Catalog::empty_with_settings();
        let files_only = catalog.search(&Query::parse("display"), SourceMask::FILES, 10);
        assert!(files_only.is_empty());
        let settings_only = catalog.search(&Query::parse("display"), SourceMask::SETTINGS, 10);
        assert!(!settings_only.is_empty());
    }

    #[test]
    fn empty_query_prefers_history() {
        let mut catalog = Catalog::empty_with_settings();
        let item = SearchItem::new(
            "app:test",
            "Test App",
            "App",
            Source::App,
            crate::model::Action::OpenPath(PathBuf::from("test.exe")),
        );
        catalog.history.record(&item);
        let hits = catalog.search(&Query::parse(""), SourceMask::ALL, 5);
        assert_eq!(hits[0].title(), "Test App");
    }

    #[test]
    fn no_match_is_empty() {
        let catalog = Catalog::empty_with_settings();
        assert!(catalog.search(&Query::parse("zzzzz"), SourceMask::ALL, 10).is_empty());
    }

    #[test]
    fn rank_dedupes_by_id_and_respects_limit() {
        let item = SearchItem::new(
            "same",
            "Same",
            "s",
            Source::File,
            crate::model::Action::OpenUri("x:".into()),
        );
        let hits = vec![
            SearchHit { item: item.clone(), score: 10, ranges: vec![] },
            SearchHit { item, score: 9, ranges: vec![] },
        ];
        assert_eq!(rank(hits, 10).len(), 1);
    }

    impl Catalog {
        fn empty_with_settings() -> Catalog {
            let mut catalog = Catalog::empty();
            catalog.settings = settings::items();
            catalog
        }
    }
}
