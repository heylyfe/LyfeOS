pub mod catalog;
pub mod config;
#[cfg(feature = "daily-adapter")]
pub mod daily;
pub mod fuzzy;
pub mod icon;
pub mod model;
pub mod recent;
pub mod search;
pub mod today;

#[cfg(all(windows, feature = "search-adapter"))]
pub mod win32;

pub use config::{Config, Hotkey};
pub use model::{Item, ItemKind, LaunchTarget, RankedItem};
pub use recent::RecentStore;
pub use search::SearchProvider;
#[cfg(all(windows, feature = "search-adapter"))]
pub use search::SearchServiceAdapter;
pub use today::TodayProvider;

use std::collections::HashSet;
use std::path::PathBuf;

pub struct Launcher<P> {
    search: P,
    install_root: PathBuf,
    recents: RecentStore,
    config: Config,
    today: Option<Box<dyn TodayProvider>>,
}

impl<P: SearchProvider> Launcher<P> {
    pub fn new(search: P, install_root: PathBuf, recents: RecentStore, config: Config) -> Self {
        Self {
            search,
            install_root,
            recents,
            config,
            today: None,
        }
    }

    pub fn with_today_provider<D: TodayProvider + 'static>(mut self, provider: D) -> Self {
        self.today = Some(Box::new(provider));
        self
    }

    pub fn home(&mut self) -> Vec<Item> {
        let recent_limit = self.config.recent_limit.min(self.config.grid_limit);
        let mut items = self.today_items();
        for item in self
            .recents
            .items()
            .iter()
            .filter(|item| item.target.path().exists())
            .take(recent_limit)
            .cloned()
        {
            if !items.iter().any(|existing| existing.id == item.id) {
                items.push(item);
            }
        }
        let mut apps = self.search.apps();
        apps.extend(catalog::installed_apps(&self.install_root));
        apps.sort_by(|left, right| {
            left.title
                .to_lowercase()
                .cmp(&right.title.to_lowercase())
                .then_with(|| left.id.cmp(&right.id))
        });
        for item in apps {
            if !items.iter().any(|existing| existing.id == item.id) {
                items.push(item);
            }
        }
        items.truncate(self.config.grid_limit);
        items
    }

    pub fn query(&mut self, query: &str) -> Vec<Item> {
        if query.trim().is_empty() {
            return self.home();
        }
        let recent_ids: HashSet<String> = self
            .recents
            .items()
            .iter()
            .map(|item| item.id.clone())
            .collect();
        let mut ranked =
            self.search
                .search(query, self.config.result_limit, self.config.file_search);
        ranked.extend(
            catalog::installed_apps(&self.install_root)
                .into_iter()
                .filter_map(|item| {
                    fuzzy::score_item(&item, query).map(|score| RankedItem::new(item, score))
                }),
        );
        ranked.extend(self.today_items().into_iter().filter_map(|item| {
            fuzzy::score_item(&item, query)
                .map(|score| RankedItem::new(item, score.saturating_add(20)))
        }));
        for item in &mut ranked {
            if recent_ids.contains(&item.item.id) {
                item.score = item.score.saturating_add(30);
            }
        }
        ranked.sort_by(compare_ranked);
        ranked.dedup_by(|next, previous| next.item.id == previous.item.id);
        ranked.truncate(self.config.result_limit);
        ranked.into_iter().map(|ranked| ranked.item).collect()
    }

    fn today_items(&mut self) -> Vec<Item> {
        self.today
            .as_mut()
            .map(|provider| provider.today())
            .unwrap_or_default()
    }

    pub fn record_activation(&mut self, item: &Item) -> std::io::Result<()> {
        self.recents.record(item)
    }

    pub fn clear_recents(&mut self) -> std::io::Result<()> {
        self.recents.clear()
    }
}

fn compare_ranked(left: &RankedItem, right: &RankedItem) -> std::cmp::Ordering {
    right
        .score
        .cmp(&left.score)
        .then_with(|| {
            left.item
                .title
                .to_lowercase()
                .cmp(&right.item.title.to_lowercase())
        })
        .then_with(|| left.item.id.cmp(&right.item.id))
}
