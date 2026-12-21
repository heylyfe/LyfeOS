use crate::{Item, ItemKind, TodayProvider};
use ::daily::app::Config as DailyConfig;
use ::daily::time::{system_now, system_zone};
use ::daily::today::TodayEntryKind;
use std::path::{Path, PathBuf};

pub struct DailyTodayProvider {
    config: DailyConfig,
    launch_path: PathBuf,
}

impl DailyTodayProvider {
    pub fn from_install_root(root: &Path) -> Self {
        Self {
            config: DailyConfig::for_user(),
            launch_path: root.join("daily").join("launch.exe"),
        }
    }

    pub fn new(config: DailyConfig, launch_path: PathBuf) -> Self {
        Self {
            config,
            launch_path,
        }
    }

    fn error_item(&self, error: String) -> Item {
        Item::new(
            "daily:error",
            "Daily unavailable",
            error,
            ItemKind::CalendarEvent,
            self.launch_path.clone(),
        )
        .with_keywords(vec!["daily".into(), "calendar".into(), "error".into()])
    }
}

impl TodayProvider for DailyTodayProvider {
    fn today(&mut self) -> Vec<Item> {
        if !self.launch_path.is_file() {
            return Vec::new();
        }
        let result = system_zone()
            .map_err(|error| error.to_string())
            .and_then(|timezone| {
                ::daily::today::today(&self.config, system_now(), timezone)
                    .map_err(|error| error.to_string())
            });
        match result {
            Ok(entries) => entries
                .into_iter()
                .map(|entry| {
                    let kind = match entry.kind {
                        TodayEntryKind::Event => ItemKind::CalendarEvent,
                        TodayEntryKind::Alarm => ItemKind::Alarm,
                    };
                    Item::new(
                        entry.id,
                        entry.title.clone(),
                        entry.subtitle,
                        kind,
                        self.launch_path.clone(),
                    )
                    .with_keywords(vec![
                        "daily".into(),
                        "today".into(),
                        entry.title,
                        match kind {
                            ItemKind::CalendarEvent => "calendar event".into(),
                            ItemKind::Alarm => "alarm".into(),
                            _ => unreachable!(),
                        },
                    ])
                })
                .collect(),
            Err(error) => vec![self.error_item(error)],
        }
    }
}
