pub mod catalog;
pub mod config;
pub mod fuzzy;
pub mod icon;
pub mod model;
pub mod recent;
pub mod search;

#[cfg(all(windows, feature = "search-adapter"))]
pub mod win32;

pub use config::{Config, Hotkey};
pub use model::{Item, ItemKind, LaunchTarget, RankedItem};
pub use recent::RecentStore;
pub use search::SearchProvider;
#[cfg(all(windows, feature = "search-adapter"))]
pub use search::SearchServiceAdapter;

use std::collections::HashSet;
use std::path::PathBuf;

pub struct Launcher<P> {
    search: P,
    install_root: PathBuf,
    recents: RecentStore,
    config: Config,
}

impl<P: SearchProvider> Launcher<P> {
    pub fn new(search: P, install_root: PathBuf, recents: RecentStore, config: Config) -> Self {
        Self {
            search,
            install_root,
            recents,
            config,
        }
    }

    pub fn home(&mut self) -> Vec<Item> {
        let recent_limit = self.config.recent_limit.min(self.config.grid_limit);
        let mut items: Vec<Item> = self
            .recents
            .items()
            .iter()
            .filter(|item| item.target.path().exists())
            .take(recent_limit)
            .cloned()
            .collect();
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
