use crate::{Item, RankedItem};

pub trait SearchProvider {
    fn apps(&mut self) -> Vec<Item>;
    fn search(&mut self, query: &str, limit: usize, include_files: bool) -> Vec<RankedItem>;
}

#[cfg(all(windows, feature = "search-adapter"))]
use crate::config::Config;
#[cfg(all(windows, feature = "search-adapter"))]
use crate::{ItemKind, LaunchTarget};
#[cfg(all(windows, feature = "search-adapter"))]
use search_core::engine::SearchConfig;
#[cfg(all(windows, feature = "search-adapter"))]
use search_core::{
    Action, CancelToken, FileUpdate, SearchHit, SearchItem, SearchRequest, SearchService, Source,
    SourceMask,
};
#[cfg(all(windows, feature = "search-adapter"))]
use std::time::Duration;

#[cfg(all(windows, feature = "search-adapter"))]
pub struct SearchServiceAdapter {
    service: SearchService,
}

#[cfg(all(windows, feature = "search-adapter"))]
impl SearchServiceAdapter {
    pub fn new(config: &Config) -> Self {
        let mut search_config = SearchConfig::default();
        search_config.catalog.include_path_apps = false;
        search_config.catalog.include_recent = false;
        search_config.catalog.include_history = false;
        search_config.catalog.history_path = None;
        search_config.catalog.recent_limit = 0;
        search_config.enable_everything = false;
        search_config.enable_file_scan = config.file_search;
        search_config.files.budget = Duration::from_millis(config.scan_budget_ms);
        search_config.files.max_results = config.result_limit;
        search_config.file_result_limit = config.result_limit;
        search_config.storage_feed = None;
        Self {
            service: SearchService::deferred(search_config),
        }
    }
}

#[cfg(all(windows, feature = "search-adapter"))]
impl SearchProvider for SearchServiceAdapter {
    fn apps(&mut self) -> Vec<Item> {
        self.service.catalog_mut().maybe_refresh();
        self.service
            .catalog()
            .apps
            .iter()
            .cloned()
            .filter_map(convert_item)
            .collect()
    }

    fn search(&mut self, query: &str, limit: usize, include_files: bool) -> Vec<RankedItem> {
        self.service.catalog_mut().maybe_refresh();
        let request = SearchRequest::new(query)
            .with_limit(limit.saturating_mul(2).max(1))
            .with_sources(SourceMask::ALL);
        let mut ranked: Vec<RankedItem> = self
            .service
            .search_local(&request)
            .iter()
            .cloned()
            .filter_map(convert_hit)
            .collect();
        if include_files && !query.trim().is_empty() {
            self.service
                .search_files(&request, &CancelToken::never(), &mut |update| {
                    if let FileUpdate::Hits(hits) = update {
                        ranked.extend(hits.iter().cloned().filter_map(convert_hit));
                    }
                });
        }
        ranked.sort_by(compare_ranked);
        ranked.dedup_by(|next, previous| next.item.id == previous.item.id);
        ranked.truncate(limit);
        ranked
    }
}

#[cfg(all(windows, feature = "search-adapter"))]
fn convert_hit(hit: SearchHit) -> Option<RankedItem> {
    convert_item(hit.item).map(|item| RankedItem::new(item, hit.score))
}

#[cfg(all(windows, feature = "search-adapter"))]
fn convert_item(item: SearchItem) -> Option<Item> {
    let kind = match item.source {
        Source::App => ItemKind::WindowsApp,
        Source::File => ItemKind::File,
        Source::Folder => ItemKind::Folder,
        Source::Setting | Source::Search => return None,
    };
    let Action::OpenPath(path) = item.action else {
        return None;
    };
    let target = LaunchTarget::OpenPath(path.clone());
    Some(Item {
        id: item.id,
        title: item.title,
        subtitle: item.subtitle,
        kind,
        target,
        keywords: item.keywords,
    })
}

#[cfg(all(windows, feature = "search-adapter"))]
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
