use crate::{Item, ItemKind, TodayProvider};
use ::daily_core::app::Config as DailyConfig;
use ::daily_core::time::{system_now, system_zone};
use ::daily_core::today::TodayEntryKind;
use std::path::{Path, PathBuf};

pub struct DailyTodayProvider {
    config: DailyConfig,
    event_launch_path: PathBuf,
    alarm_launch_path: PathBuf,
}

impl DailyTodayProvider {
    pub fn from_install_root(root: &Path) -> Self {
        Self::with_launch_paths(
            DailyConfig::for_user(),
            root.join("calendar").join("launch.exe"),
            root.join("clock").join("launch.exe"),
        )
    }

    pub fn new(config: DailyConfig, launch_path: PathBuf) -> Self {
        Self::with_launch_paths(config, launch_path.clone(), launch_path)
    }

    pub fn with_launch_paths(
        config: DailyConfig,
        event_launch_path: PathBuf,
        alarm_launch_path: PathBuf,
    ) -> Self {
        Self {
            config,
            event_launch_path,
            alarm_launch_path,
        }
    }

    fn error_item(&self, error: String) -> Item {
        let (target, kind) = if self.event_launch_path.is_file() {
            (&self.event_launch_path, ItemKind::CalendarEvent)
        } else {
            (&self.alarm_launch_path, ItemKind::Alarm)
        };
        Item::new(
            "daily:error",
            "Daily unavailable",
            error,
            kind,
            target.clone(),
        )
        .with_keywords(vec!["daily".into(), "calendar".into(), "error".into()])
    }
}

impl TodayProvider for DailyTodayProvider {
    fn today(&mut self) -> Vec<Item> {
        if !self.event_launch_path.is_file() && !self.alarm_launch_path.is_file() {
            return Vec::new();
        }
        let result = system_zone()
            .map_err(|error| error.to_string())
            .and_then(|timezone| {
                ::daily_core::today::today(&self.config, system_now(), timezone)
                    .map_err(|error| error.to_string())
            });
        match result {
            Ok(entries) => entries
                .into_iter()
                .filter_map(|entry| {
                    let (kind, target) = match entry.kind {
                        TodayEntryKind::Event => (ItemKind::CalendarEvent, &self.event_launch_path),
                        TodayEntryKind::Alarm => (ItemKind::Alarm, &self.alarm_launch_path),
                    };
                    if !target.is_file() {
                        return None;
                    }
                    Some(
                        Item::new(
                            entry.id,
                            entry.title.clone(),
                            entry.subtitle,
                            kind,
                            target.clone(),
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
                        ]),
                    )
                })
                .collect(),
            Err(error) => vec![self.error_item(error)],
        }
    }
}
