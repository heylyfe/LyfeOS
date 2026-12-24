pub mod actions;
#[cfg(all(windows, feature = "search-adapter"))]
mod backdrop;
pub mod catalog;
pub mod config;
#[cfg(feature = "daily-adapter")]
pub mod daily;
pub mod desktop;
#[cfg(all(windows, feature = "search-adapter"))]
pub mod desktop_win32;
pub mod fuzzy;
mod icon;
#[cfg(all(windows, feature = "search-adapter"))]
mod look;
pub mod model;
pub mod recent;
pub mod search;
pub mod today;

#[cfg(all(windows, feature = "search-adapter"))]
pub mod system;
#[cfg(all(windows, feature = "search-adapter"))]
pub mod win32;

pub use actions::{ActionBackend, Activation, CoreActions, JarvisPending, JarvisTurn, NoopActions};
pub use config::{Config, Hotkey};
pub use desktop::{Desktop, OpenWindow, SoundApp, WindowAction};
pub use model::{Item, ItemKind, LaunchTarget, RankedItem};
pub use recent::RecentStore;
pub use search::SearchProvider;
#[cfg(all(windows, feature = "search-adapter"))]
pub use search::SearchServiceAdapter;
pub use today::TodayProvider;

use ::daily_core::clock::ClockNow;
use jarvis_core::setups::LocalSetups;
use std::collections::HashSet;
use std::path::PathBuf;

pub struct Launcher<P> {
    search: P,
    install_root: PathBuf,
    recents: RecentStore,
    config: Config,
    actions: Box<dyn ActionBackend>,
    pending_jarvis: Option<String>,
    today: Option<Box<dyn TodayProvider>>,
    desktop: Option<Box<dyn Desktop>>,
    setups_folder: Option<PathBuf>,
}

impl<P: SearchProvider> Launcher<P> {
    pub fn new(search: P, install_root: PathBuf, recents: RecentStore, config: Config) -> Self {
        Self {
            search,
            install_root,
            recents,
            config,
            actions: Box::new(NoopActions),
            pending_jarvis: None,
            today: None,
            desktop: None,
            setups_folder: jarvis_core::setups::default_folder(),
        }
    }

    pub fn with_actions(mut self, actions: Box<dyn ActionBackend>) -> Self {
        self.actions = actions;
        self
    }

    pub fn with_today_provider<D: TodayProvider + 'static>(mut self, provider: D) -> Self {
        self.today = Some(Box::new(provider));
        self
    }

    pub fn with_setups_folder(mut self, folder: PathBuf) -> Self {
        self.setups_folder = Some(folder);
        self
    }

    pub fn with_desktop(mut self, desktop: Box<dyn Desktop>) -> Self {
        self.desktop = Some(desktop);
        self
    }

    pub fn home(&mut self) -> Vec<Item> {
        let recent_limit = self.config.recent_limit.min(self.config.grid_limit);
        let mut items = self.today_items();
        for item in self
            .recents
            .items()
            .iter()
            .filter(|item| item.target.path().is_some_and(|path| path.exists()))
            .take(recent_limit)
            .cloned()
        {
            if !items.iter().any(|existing| existing.id == item.id) {
                items.push(item);
            }
        }
        let mut apps = self.search.apps();
        let own = catalog::installed_apps(&self.install_root);
        apps.retain(|item| !catalog::is_shortcut_of(item, &own));
        apps.extend(own);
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
        self.query_with(query, self.config.file_search)
    }

    /// Looking through files is the slow part: the window shows the rest first.
    pub fn searches_files(&self, query: &str) -> bool {
        self.config.file_search && !query.trim().is_empty()
    }

    pub fn query_with(&mut self, query: &str, files: bool) -> Vec<Item> {
        if query.trim().is_empty() {
            return self.home();
        }
        let quick = actions::quick_item(query, &self.install_root, self.pending_jarvis.as_deref());
        // "note de frais" can be a file as well.
        let note = match quick {
            Some(item) if item.kind == ItemKind::Note => Some(item),
            Some(item) => return vec![item],
            None => None,
        };
        let event = actions::event_item(query);
        let desktop = self.desktop.as_deref_mut();
        let (doing, open) = desktop.map_or_else(Default::default, |desktop| {
            (
                desktop::action_items(query, desktop),
                desktop::window_items(query, desktop),
            )
        });
        let recent_ids: HashSet<String> = self
            .recents
            .items()
            .iter()
            .map(|item| item.id.clone())
            .collect();
        let mut ranked = self.search.search(query, self.config.result_limit, files);
        let own = catalog::installed_apps(&self.install_root);
        ranked.retain(|ranked| !catalog::is_shortcut_of(&ranked.item, &own));
        ranked.extend(own.into_iter().filter_map(|item| {
            fuzzy::score_item(&item, query).map(|score| RankedItem::new(item, score))
        }));
        ranked.extend(self.setup_items().into_iter().filter_map(|item| {
            fuzzy::score_item(&item, query).map(|score| RankedItem::new(item, score))
        }));
        ranked.extend(self.today_items().into_iter().filter_map(|item| {
            fuzzy::score_item(&item, query)
                .map(|score| RankedItem::new(item, score.saturating_add(20)))
        }));
        ranked.extend(open);
        for item in &mut ranked {
            if recent_ids.contains(&item.item.id) {
                item.score = item.score.saturating_add(30);
            }
            // The first result is the big one: an app you are typing the name
            // of goes before a note or file that starts the same way.
            let typed = query.trim().to_lowercase();
            let named = |name: &String| name.to_lowercase().starts_with(&typed);
            let app = match item.item.kind {
                ItemKind::LyfeOsApp | ItemKind::WindowsApp | ItemKind::Workspace => {
                    named(&item.item.title)
                }
                // The keyword of an open window is its app.
                ItemKind::Window => item.item.keywords.iter().any(named),
                _ => false,
            };
            if app {
                item.score = item.score.saturating_add(10_000);
                // "calc": ours goes before Windows' own, also when that one was
                // opened lately, which counts for 30.
                if item.item.kind == ItemKind::LyfeOsApp {
                    item.score = item.score.saturating_add(31);
                }
            }
        }
        ranked.sort_by(compare_ranked);
        ranked.dedup_by(|next, previous| next.item.id == previous.item.id);
        ranked.truncate(self.config.result_limit);
        let mut items: Vec<Item> = ranked.into_iter().map(|ranked| ranked.item).collect();
        if let Some((item, certain)) = event {
            // Enter opens the first row, so only a day and a time together go there.
            items.truncate(self.config.result_limit.saturating_sub(1));
            items.insert(if certain { 0 } else { items.len() }, item);
        }
        items.splice(0..0, note.into_iter().chain(doing));
        items.truncate(self.config.result_limit);
        items
    }

    pub fn activate(&mut self, item: &Item, now: ClockNow) -> Result<Activation, String> {
        match &item.target {
            LaunchTarget::OpenPath(path) => Ok(Activation::OpenPath(path.clone())),
            LaunchTarget::Inline => Ok(match item.title.strip_prefix("= ") {
                Some(answer) if item.kind == ItemKind::Calculator => {
                    Activation::Copy(answer.to_string())
                }
                _ => Activation::None,
            }),
            LaunchTarget::OpenSetup(name) => {
                self.setups()?.start(name).map_err(|e| e.to_string())?;
                Ok(Activation::Done { restore: false })
            }
            LaunchTarget::Window { id, action } => {
                self.desktop()?.act(*id, *action)?;
                Ok(Activation::Done {
                    restore: *action != WindowAction::Switch,
                })
            }
            LaunchTarget::Mute { app, muted } => {
                self.desktop()?.mute(app, *muted)?;
                Ok(Activation::Done { restore: true })
            }
            LaunchTarget::Timer { label, duration_ms } => {
                let clock = catalog::installed_apps(&self.install_root)
                    .into_iter()
                    .find(|item| item.id == "lyfeos:clock")
                    .ok_or_else(|| {
                        "Clock is not installed; no timer was created. Install Clock through Setup"
                            .to_string()
                    })?;
                let path = clock
                    .target
                    .path()
                    .map(std::path::Path::to_path_buf)
                    .ok_or_else(|| "Clock has no stable launch.exe target".to_string())?;
                self.actions.start_timer(label, *duration_ms, now)?;
                Ok(Activation::OpenDaily(path))
            }
            LaunchTarget::Note { title, text } => {
                let response = self.actions.create_note(title, text, now)?;
                Ok(Activation::Results(vec![Item::inline(
                    "action:note:result",
                    if response.is_empty() {
                        "Sticky note created".to_string()
                    } else {
                        response
                    },
                    "Notes · sticky note created",
                    ItemKind::Note,
                )]))
            }
            LaunchTarget::Event { text } => {
                let response = self.actions.create_event(text, now)?;
                Ok(Activation::Results(vec![Item::inline(
                    "action:event:result",
                    response,
                    "Calendar · event saved",
                    ItemKind::CalendarEvent,
                )]))
            }
            LaunchTarget::AskJarvis(prompt) => {
                let turn = self.actions.ask_jarvis(prompt)?;
                self.pending_jarvis = turn.pending.as_ref().map(|pending| pending.id.clone());
                Ok(Activation::Results(actions::jarvis_items(turn)))
            }
            LaunchTarget::JarvisConfirm { id, approve } => {
                let turn = self.actions.confirm_jarvis(id, *approve)?;
                self.pending_jarvis = None;
                Ok(Activation::Results(actions::jarvis_items(turn)))
            }
        }
    }

    fn setups(&self) -> Result<LocalSetups, String> {
        let folder = self
            .setups_folder
            .clone()
            .ok_or("There is no Windows user profile")?;
        let program = self.install_root.join("workspaces").join("launch.exe");
        Ok(LocalSetups::new(folder, program))
    }

    /// The setups of Workspaces, when that app is installed.
    fn setup_items(&self) -> Vec<Item> {
        let installed = catalog::installed_apps(&self.install_root);
        let (true, Ok(setups)) = (
            installed.iter().any(|item| item.id == "lyfeos:workspaces"),
            self.setups(),
        ) else {
            return Vec::new();
        };
        let item = |name: String| {
            let id = format!("setup:{name}");
            Item::inline(id, &name, "Opens these windows", ItemKind::Workspace)
                .with_target(LaunchTarget::OpenSetup(name))
        };
        setups.names().into_iter().map(item).collect()
    }

    fn desktop(&mut self) -> Result<&mut (dyn Desktop + 'static), String> {
        self.desktop
            .as_deref_mut()
            .ok_or_else(|| "Window actions are not connected".to_string())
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
