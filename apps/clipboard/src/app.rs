use eframe::egui::{
    Button, ComboBox, Context, Event, Key, ScrollArea, Style, TextEdit, Theme, ViewportCommand,
};
use eframe::{App, NativeOptions};
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use hotkeys::{Keys, Saved, Shortcut};
use std::error::Error;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use zeroize::Zeroizing;

use crate::content::ClipboardContent;
use crate::history::{CaptureOutcome, ExclusionReason, History, HistoryConfig};
use crate::pins::{PinDraft, PinError, PinStore, GENERAL_CATEGORY_ID};
use crate::platform::{
    platform_clipboard, platform_listener, press_paste, press_paste_after_hiding,
    system_reduced_motion, system_work_area, wake_popup, ClipboardBackend, ClipboardError,
    ClipboardListener,
};
use crate::queue::PasteQueue;
use crate::storage::{PinStorage, Storage, StorageError};
use crate::theme::{DisplayMetrics, PopupThemePreference, ThemeKind, ThemeMapping};
use crate::transform::Change;

const CHANGED: &str = "Copied the changed text. Press Ctrl+V where it should go";

pub struct PopupStores {
    pub history: History,
    pub pins: PinStore,
    pub history_storage: Storage,
    pub pin_storage: PinStorage,
    pub passphrase: Option<Zeroizing<String>>,
}

impl PopupStores {
    fn passphrase(&self) -> Option<&str> {
        self.passphrase
            .as_ref()
            .map(|passphrase| passphrase.as_str())
    }

    fn save_history(&self) -> Result<(), StorageError> {
        self.history_storage.save(&self.history, self.passphrase())
    }

    fn save_pins(&self) -> Result<(), StorageError> {
        self.pin_storage.save(&self.pins, self.passphrase())
    }

    fn policy(&self) -> HistoryConfig {
        self.history.config().clone()
    }
}

/// Opens the popup. Without `show` it also takes its shortcut and stays, hidden,
/// when closed. With `show`, or when Helper owns the hotkey, it exits when closed.
pub fn run_popup(stores: PopupStores, show: bool) -> Result<(), Box<dyn Error>> {
    let manager = if show {
        None
    } else {
        let manager = GlobalHotKeyManager::new()?;
        match manager.register(chosen(Shortcut::Clipboard)) {
            Ok(()) => Some(manager),
            Err(global_hotkey::Error::AlreadyRegistered(_)) => None,
            Err(error) => return Err(error.into()),
        }
    };
    let options = NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_icon(eframe::egui::IconData {
                rgba: design_tokens::ui::IconKind::Clipboard.rgba(64),
                width: 64,
                height: 64,
            })
            .with_inner_size([700.0, 640.0])
            .with_min_inner_size([480.0, 320.0])
            .with_always_on_top(),
        ..NativeOptions::default()
    };
    eframe::run_native(
        "Clipboard",
        options,
        Box::new(move |creation| {
            let display = DisplayMetrics::new(creation.egui_ctx.pixels_per_point())
                .unwrap_or(DisplayMetrics { scale: 1.0 });
            let work_area =
                system_work_area().unwrap_or((1920.0 * display.scale, 1080.0 * display.scale));
            let initial_size = display.fit_size((700.0, 640.0), (480.0, 320.0), work_area);
            let minimum_size = display.fit_size((480.0, 320.0), (1.0, 1.0), work_area);
            creation
                .egui_ctx
                .send_viewport_cmd(ViewportCommand::InnerSize(eframe::egui::vec2(
                    initial_size.0,
                    initial_size.1,
                )));
            creation
                .egui_ctx
                .send_viewport_cmd(ViewportCommand::MinInnerSize(eframe::egui::vec2(
                    minimum_size.0,
                    minimum_size.1,
                )));
            // Opens at once: eframe shows its window after the first frame whatever
            // is asked, and a hidden popup would be an empty window.
            let hotkey_pressed = Arc::new(AtomicBool::new(true));
            let flag = Arc::clone(&hotkey_pressed);
            let context = creation.egui_ctx.clone();
            let next_pressed = Arc::new(AtomicBool::new(false));
            let next_flag = Arc::clone(&next_pressed);
            let next_hotkey = chosen(Shortcut::PasteNext);
            let next_id = next_hotkey.id();
            GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
                if event.id == next_id {
                    // On release, so the key itself cannot mix with the Ctrl+V.
                    if event.state == HotKeyState::Released {
                        next_flag.store(true, Ordering::Release);
                        context.request_repaint();
                    }
                } else if event.state == HotKeyState::Pressed {
                    flag.store(true, Ordering::Release);
                    context.request_repaint();
                }
                wake_popup();
            }));
            Ok(Box::new(PopupApp::new(
                stores,
                manager,
                hotkey_pressed,
                next_pressed,
                next_hotkey,
            )))
        }),
    )
    .map_err(|error| std::io::Error::other(error.to_string()))?;
    Ok(())
}

/// The keys of a shortcut, for the library that egui apps need.
fn chosen(shortcut: Shortcut) -> HotKey {
    let read = |keys: Keys| keys.to_string().replace("Win+", "Super+").parse();
    let own = read(Saved::load().keys(shortcut));
    own.or_else(|_| read(shortcut.default_keys()))
        .expect("the default keys are known")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Selection {
    Pin(u64),
    History(u64),
}

#[derive(Clone)]
struct EditState {
    pin_id: Option<u64>,
    history_id: Option<u64>,
    pending_content: Option<ClipboardContent>,
    pending_source_app: Option<String>,
    label: String,
    category: String,
    text: String,
    content_editable: bool,
    image_warning: bool,
    allow_sensitive: bool,
    warning: Option<String>,
}

enum UiAction {
    PastePin(u64),
    PasteHistory(u64),
    Queue(Selection),
    StopQueue,
    Change(Change),
    NewPin(u64),
    PinCurrent,
    EditPin(u64),
    SaveEdit(EditState),
    MovePin(u64, i32),
    DeletePin(u64),
    AddCategory(String),
    RenameCategory(u64, String),
    MoveCategory(u64, i32),
    DeleteCategory(u64),
    ClearHistory,
    Hide,
    Exit,
}

struct PinRow {
    id: u64,
    label: String,
    summary: String,
    kind: &'static str,
    category_name: String,
}

struct HistoryRow {
    id: u64,
    summary: String,
    kind: &'static str,
}

struct PopupApp {
    stores: PopupStores,
    /// `None` when opened for one use.
    hotkey_manager: Option<GlobalHotKeyManager>,
    hotkey_pressed: Arc<AtomicBool>,
    next_pressed: Arc<AtomicBool>,
    queue: PasteQueue,
    /// Holds the hotkey for the next item.
    next_hotkey: Option<GlobalHotKeyManager>,
    /// The keys it takes, read when the window opened.
    next_keys: HotKey,
    next_words: String,
    plain: bool,
    listener: Option<Box<dyn ClipboardListener>>,
    backend: Box<dyn ClipboardBackend>,
    visible: bool,
    exiting: bool,
    query: String,
    /// Put the caret in the search box on the next frame.
    focus_search: bool,
    search_focused: bool,
    /// A name of a category is being typed.
    naming: bool,
    /// Finishes a paste after the popup is gone.
    pasting: Option<std::thread::JoinHandle<()>>,
    /// The pin whose Delete was pressed once.
    confirm_delete: Option<u64>,
    selected: Option<Selection>,
    pin_results: Vec<u64>,
    history_results: Vec<u64>,
    status: Option<String>,
    editing: Option<EditState>,
    new_category: String,
    managed_category: u64,
    category_name_edit: String,
    confirm_clear: bool,
    theme_preference: PopupThemePreference,
    mapping: ThemeMapping,
    applied_theme: Option<(ThemeKind, bool)>,
}

impl PopupApp {
    fn new(
        stores: PopupStores,
        hotkey_manager: Option<GlobalHotKeyManager>,
        hotkey_pressed: Arc<AtomicBool>,
        next_pressed: Arc<AtomicBool>,
        next_keys: HotKey,
    ) -> Self {
        Self {
            stores,
            hotkey_manager,
            hotkey_pressed,
            next_pressed,
            queue: PasteQueue::default(),
            next_hotkey: None,
            next_keys,
            next_words: Saved::load().keys(Shortcut::PasteNext).to_string(),
            plain: false,
            listener: None,
            backend: platform_clipboard(),
            visible: false,
            exiting: false,
            query: String::new(),
            focus_search: true,
            search_focused: true,
            naming: false,
            pasting: None,
            confirm_delete: None,
            selected: None,
            pin_results: Vec::new(),
            history_results: Vec::new(),
            status: Some("Hidden: clipboard listening is stopped".to_string()),
            editing: None,
            new_category: String::new(),
            managed_category: GENERAL_CATEGORY_ID,
            category_name_edit: "General".to_string(),
            confirm_clear: false,
            theme_preference: PopupThemePreference::System,
            mapping: ThemeMapping::embedded(ThemeKind::Light)
                .expect("canonical light theme must be valid"),
            applied_theme: None,
        }
    }

    fn apply_theme(&mut self, context: &Context) {
        let system = context.input(|input| input.raw.system_theme);
        let reduced_motion = system_reduced_motion();
        let kind = self.theme_preference.resolve(system);
        if self.applied_theme == Some((kind, reduced_motion)) {
            return;
        }
        let mapping = ThemeMapping::embedded(kind).expect("canonical theme must be valid");
        let mut style = Style::default();
        mapping.apply(&mut style, reduced_motion);
        context.set_style_of(Theme::Light, style.clone());
        context.set_style_of(Theme::Dark, style);
        context.set_theme(match kind {
            ThemeKind::Light => Theme::Light,
            ThemeKind::Dark | ThemeKind::HighContrast => Theme::Dark,
        });
        self.mapping = mapping;
        self.applied_theme = Some((kind, reduced_motion));
    }

    fn set_visible(&mut self, context: &Context, visible: bool) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        context.send_viewport_cmd(ViewportCommand::Visible(visible));
        self.editing = None;
        self.confirm_clear = false;
        self.confirm_delete = None;
        if visible {
            self.focus_search = true;
            self.selected = None;
            context.send_viewport_cmd(ViewportCommand::Focus);
            let mut listener = platform_listener();
            match listener.start() {
                Ok(()) => {
                    self.listener = Some(listener);
                    self.status = Some("Copies are kept while this window is open".to_string());
                }
                Err(error) => self.status = Some(error.to_string()),
            }
            self.capture_current();
            context.request_repaint_after(Duration::from_millis(100));
        } else {
            if let Some(mut listener) = self.listener.take() {
                if let Err(error) = listener.stop() {
                    self.status = Some(error.to_string());
                }
            }
            self.status = Some("Hidden: clipboard listening is stopped".to_string());
            self.queue.collecting = false;
            self.exit_if_finished(context);
        }
    }

    /// Opened for one use, Clipboard stays until the queue is pasted.
    fn exit_if_finished(&mut self, context: &Context) {
        if self.hotkey_manager.is_none() && !self.visible && self.queue.is_empty() {
            self.exiting = true;
            context.send_viewport_cmd(ViewportCommand::Close);
            // Closing takes one more update, and the window is hidden by then.
            wake_popup();
        }
    }

    /// Takes or gives back the hotkey, to match the queue.
    fn sync_next_hotkey(&mut self) {
        if self.queue.is_empty() {
            self.next_hotkey = None;
        } else if self.next_hotkey.is_none() {
            let manager = GlobalHotKeyManager::new().and_then(|manager| {
                manager.register(self.next_keys)?;
                Ok(manager)
            });
            match manager {
                Ok(manager) => self.next_hotkey = Some(manager),
                Err(_) => {
                    self.queue.clear();
                    self.status = Some(
                        "Another app or Clipboard window uses the keys that paste the next item, so pasting in order is off"
                            .to_string(),
                    );
                }
            }
        }
    }

    fn paste_next(&mut self, context: &Context) {
        let Some(next) = self.queue.next().cloned() else {
            return;
        };
        if self.visible && context.input(|input| input.focused) {
            self.status = Some(format!(
                "Click where the text should go, then press {}",
                self.next_words
            ));
            return;
        }
        let next = if self.plain { next.plain() } else { next };
        if let Err(error) = self.backend.write(&next) {
            self.status = Some(error.to_string());
            return;
        }
        self.queue.done();
        self.status = Some(if !press_paste() {
            "Press Ctrl+V: Windows did not let Clipboard do it".to_string()
        } else if self.queue.is_empty() {
            "Pasted the last item".to_string()
        } else {
            format!("Pasted, {} left", self.queue.len())
        });
        self.sync_next_hotkey();
        self.exit_if_finished(context);
    }

    fn capture_current(&mut self) {
        match self.backend.read() {
            Ok(Some(snapshot)) => {
                let copied = snapshot.content.clone();
                let result = self.stores.history.capture_content(
                    snapshot.content,
                    snapshot.source_app.as_deref(),
                    unix_time_ms(),
                );
                match result {
                    Ok(outcome) => {
                        // What history refuses, such as a password, is not queued either.
                        if !matches!(outcome, CaptureOutcome::Excluded(_)) {
                            self.queue.collect(&copied);
                        }
                        if let Err(error) = self.stores.save_history() {
                            self.status = Some(error.to_string());
                        } else {
                            self.status = match outcome {
                                CaptureOutcome::Excluded(ExclusionReason::Empty) => None,
                                CaptureOutcome::Excluded(reason) => Some(format!(
                                    "On the clipboard, but not kept in history: {reason}"
                                )),
                                // Our own copy, reported back by Windows.
                                _ if self.status.as_deref() == Some(CHANGED) => {
                                    Some(CHANGED.into())
                                }
                                _ => Some("Copies are kept while this window is open".into()),
                            };
                        }
                    }
                    Err(error) => self.status = Some(error.to_string()),
                }
            }
            Ok(None) => self.status = Some("Clipboard has no supported content".to_string()),
            Err(ClipboardError::ExcludedByOwner) => {
                self.status = Some("Clipboard owner excluded this content".to_string())
            }
            Err(error) => self.status = Some(error.to_string()),
        }
    }

    fn paste_pin(&mut self, context: &Context, id: u64) {
        let content = self.stores.pins.pin(id).map(|pin| pin.content.clone());
        if let Some(content) = content {
            self.paste_as(context, content, self.plain);
        }
    }

    fn paste_history(&mut self, context: &Context, id: u64) {
        let content = self
            .stores
            .history
            .entry(id)
            .map(|entry| entry.content.clone());
        if let Some(content) = content {
            self.paste_as(context, content, self.plain);
        }
    }

    /// Puts it on the clipboard, gets out of the way and presses Ctrl+V in the
    /// window that was used before.
    fn paste_as(&mut self, context: &Context, content: ClipboardContent, plain: bool) {
        let content = if plain { content.plain() } else { content };
        match self.backend.write(&content) {
            Ok(()) => {
                self.pasting = Some(press_paste_after_hiding());
                self.set_visible(context, false);
            }
            Err(error) => self.status = Some(error.to_string()),
        }
    }

    /// The chosen item, or what is on the clipboard now. That one may be
    /// something history refuses to keep, such as a long link.
    fn text_to_change(&mut self) -> Option<String> {
        let content = match self.selected {
            Some(selection) => self.content(selection)?,
            None => self.backend.read().ok()??.content,
        };
        match &content {
            ClipboardContent::Text(text) => Some(text.clone()),
            ClipboardContent::RichText(rich) => Some(rich.plain_text.clone()),
            _ => None,
        }
    }

    /// Copies a changed version of the text. Windows then reports it as a new
    /// copy, so the text it came from stays in history.
    fn change_text(&mut self, change: Change) {
        let Some(text) = self.text_to_change() else {
            self.status = Some("Copy or choose a text first".to_string());
            return;
        };
        let changed = change.apply(&text).map(ClipboardContent::Text);
        self.status = Some(match changed {
            Ok(content) => match self.backend.write(&content) {
                Ok(()) => CHANGED.to_string(),
                Err(error) => error.to_string(),
            },
            Err(reason) => reason.to_string(),
        });
    }

    fn content(&self, selection: Selection) -> Option<ClipboardContent> {
        match selection {
            Selection::Pin(id) => self.stores.pins.pin(id).map(|pin| pin.content.clone()),
            Selection::History(id) => {
                let entry = self.stores.history.entry(id);
                entry.map(|entry| entry.content.clone())
            }
        }
    }

    fn paste_selection(&mut self, context: &Context) {
        match self.selected {
            Some(Selection::Pin(id)) => self.paste_pin(context, id),
            Some(Selection::History(id)) => self.paste_history(context, id),
            None => {}
        }
    }

    fn move_selection(&mut self, delta: i32) {
        let mut selections: Vec<Selection> = self
            .pin_results
            .iter()
            .map(|id| Selection::Pin(*id))
            .chain(
                self.history_results
                    .iter()
                    .map(|id| Selection::History(*id)),
            )
            .collect();
        if selections.is_empty() {
            return;
        }
        let current = self
            .selected
            .and_then(|selected| selections.iter().position(|item| *item == selected))
            .map(|position| position as i32)
            .unwrap_or(if delta >= 0 { -1 } else { 0 });
        let next = (current + delta).rem_euclid(selections.len() as i32) as usize;
        self.selected = Some(selections.remove(next));
    }

    fn handle_keys(&mut self, context: &Context) {
        if !self.visible || self.editing.is_some() {
            return;
        }
        let (escape, enter, up, down, number, shift, unmodified) = context.input(|input| {
            let mut escape = false;
            let mut enter = false;
            let mut up = false;
            let mut down = false;
            let mut number = None;
            for event in &input.events {
                if let Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    ..
                } = event
                {
                    match key {
                        Key::Escape => escape = true,
                        Key::Enter => enter = true,
                        Key::ArrowUp => up = true,
                        Key::ArrowDown => down = true,
                        Key::Num1 => number = Some(0),
                        Key::Num2 => number = Some(1),
                        Key::Num3 => number = Some(2),
                        Key::Num4 => number = Some(3),
                        Key::Num5 => number = Some(4),
                        Key::Num6 => number = Some(5),
                        Key::Num7 => number = Some(6),
                        Key::Num8 => number = Some(7),
                        Key::Num9 => number = Some(8),
                        _ => {}
                    }
                }
            }
            (
                escape,
                enter,
                up,
                down,
                number,
                input.modifiers.shift,
                input.modifiers.is_none(),
            )
        });
        if escape {
            self.set_visible(context, false);
            return;
        }
        if up {
            self.move_selection(-1);
        }
        if down {
            self.move_selection(1);
        }
        if self.naming {
            return;
        }
        if enter && shift {
            if let Some(content) = self.selected.and_then(|selected| self.content(selected)) {
                self.paste_as(context, content, true);
            }
        } else if enter {
            self.paste_selection(context);
        }
        if unmodified && !self.search_focused {
            if let Some(index) = number {
                if let Some(id) = self.pin_results.get(index).copied() {
                    self.paste_pin(context, id);
                }
            }
        }
    }

    fn open_new_pin(&mut self, history_id: u64) {
        let Some(entry) = self.stores.history.entry(history_id) else {
            return;
        };
        let content_editable = matches!(
            entry.content,
            ClipboardContent::Text(_) | ClipboardContent::RichText(_)
        );
        let image_warning = matches!(entry.content, ClipboardContent::Image(_));
        self.editing = Some(EditState {
            pin_id: None,
            history_id: Some(history_id),
            pending_content: None,
            pending_source_app: None,
            label: entry.content.summary(60),
            category: "General".to_string(),
            text: entry.text().unwrap_or("").to_string(),
            content_editable,
            image_warning,
            allow_sensitive: false,
            warning: None,
        });
    }

    fn open_current_pin(&mut self) {
        match self.backend.read() {
            Ok(Some(snapshot)) => {
                let content_editable = matches!(
                    snapshot.content,
                    ClipboardContent::Text(_) | ClipboardContent::RichText(_)
                );
                let image_warning = matches!(snapshot.content, ClipboardContent::Image(_));
                let label = snapshot.content.summary(60);
                let text = match &snapshot.content {
                    ClipboardContent::Text(text) => text.clone(),
                    ClipboardContent::RichText(rich) => rich.plain_text.clone(),
                    _ => String::new(),
                };
                self.editing = Some(EditState {
                    pin_id: None,
                    history_id: None,
                    pending_content: Some(snapshot.content),
                    pending_source_app: snapshot.source_app,
                    label,
                    category: "General".to_string(),
                    text,
                    content_editable,
                    image_warning,
                    allow_sensitive: false,
                    warning: None,
                });
            }
            Ok(None) => self.status = Some("Clipboard has no supported content".to_string()),
            Err(error) => self.status = Some(error.to_string()),
        }
    }

    fn open_edit_pin(&mut self, pin_id: u64) {
        let Some(pin) = self.stores.pins.pin(pin_id) else {
            return;
        };
        let category = self
            .stores
            .pins
            .category(pin.category_id)
            .map(|category| category.name.clone())
            .unwrap_or_else(|| "General".to_string());
        let content_editable = matches!(
            pin.content,
            ClipboardContent::Text(_) | ClipboardContent::RichText(_)
        );
        let image_warning = matches!(pin.content, ClipboardContent::Image(_));
        let text = match &pin.content {
            ClipboardContent::Text(text) => text.clone(),
            ClipboardContent::RichText(rich) => rich.plain_text.clone(),
            _ => String::new(),
        };
        self.editing = Some(EditState {
            pin_id: Some(pin_id),
            history_id: None,
            pending_content: None,
            pending_source_app: None,
            label: pin.label.clone(),
            category,
            text,
            content_editable,
            image_warning,
            allow_sensitive: false,
            warning: None,
        });
    }

    fn save_edit(&mut self, state: EditState) {
        let policy = self.stores.policy();
        let result = if let Some(pin_id) = state.pin_id {
            let Some(pin) = self.stores.pins.pin(pin_id) else {
                self.status = Some("Pin no longer exists".to_string());
                return;
            };
            let content = edited_content(&pin.content, &state.text, state.content_editable);
            let source_app = pin.source_app.clone();
            self.stores.pins.update_pin(
                pin_id,
                PinDraft::new(
                    content,
                    &state.label,
                    &state.category,
                    source_app.as_deref(),
                    unix_time_ms(),
                )
                .allow_sensitive(state.allow_sensitive),
                &policy,
            )
        } else if let Some(history_id) = state.history_id {
            let Some(entry) = self.stores.history.entry(history_id) else {
                self.status = Some("History entry no longer exists".to_string());
                return;
            };
            let content = edited_content(&entry.content, &state.text, state.content_editable);
            self.stores
                .pins
                .create_pin(
                    PinDraft::new(
                        content,
                        &state.label,
                        &state.category,
                        entry.source_app.as_deref(),
                        unix_time_ms(),
                    )
                    .allow_sensitive(state.allow_sensitive),
                    &policy,
                )
                .map(|_| ())
        } else if let Some(pending) = state.pending_content.clone() {
            let content = edited_content(&pending, &state.text, state.content_editable);
            self.stores
                .pins
                .create_pin(
                    PinDraft::new(
                        content,
                        &state.label,
                        &state.category,
                        state.pending_source_app.as_deref(),
                        unix_time_ms(),
                    )
                    .allow_sensitive(state.allow_sensitive),
                    &policy,
                )
                .map(|_| ())
        } else {
            return;
        };
        match result {
            Ok(_) => {
                if let Err(error) = self.stores.save_pins() {
                    self.status = Some(error.to_string());
                } else {
                    self.status = Some("Pins saved".to_string());
                    self.editing = None;
                }
            }
            Err(PinError::SensitiveWarning(kind)) => {
                let mut state = state;
                state.warning = Some(PinError::SensitiveWarning(kind).to_string());
                self.editing = Some(state);
            }
            Err(error) => {
                self.status = Some(error.to_string());
                self.editing = Some(state);
            }
        }
    }

    fn handle_action(&mut self, context: &Context, action: UiAction) {
        match action {
            UiAction::PastePin(id) => self.paste_pin(context, id),
            UiAction::PasteHistory(id) => self.paste_history(context, id),
            UiAction::Queue(selection) => {
                if let Some(content) = self.content(selection) {
                    self.queue.add(content);
                    self.sync_next_hotkey();
                }
            }
            UiAction::StopQueue => {
                self.queue.clear();
                self.sync_next_hotkey();
            }
            UiAction::Change(change) => self.change_text(change),
            UiAction::NewPin(id) => self.open_new_pin(id),
            UiAction::PinCurrent => self.open_current_pin(),
            UiAction::EditPin(id) => self.open_edit_pin(id),
            UiAction::SaveEdit(state) => self.save_edit(state),
            UiAction::MovePin(id, delta) => {
                let Some(pin) = self.stores.pins.pin(id) else {
                    return;
                };
                let position = if delta < 0 {
                    pin.position.saturating_sub(1) as usize
                } else {
                    pin.position as usize + 1
                };
                let result =
                    self.stores
                        .pins
                        .move_pin(id, pin.category_id, position, unix_time_ms());
                self.finish_pin_mutation(result.map(|_| ()));
            }
            UiAction::DeletePin(id) => {
                let result = self.stores.pins.delete_pin(id).map(|_| ());
                self.finish_pin_mutation(result);
            }
            UiAction::AddCategory(name) => {
                let result = self
                    .stores
                    .pins
                    .create_category(&name, unix_time_ms())
                    .map(|_| ());
                self.finish_pin_mutation(result);
                self.new_category.clear();
            }
            UiAction::RenameCategory(id, name) => {
                let result = self.stores.pins.rename_category(id, &name);
                self.finish_pin_mutation(result);
            }
            UiAction::MoveCategory(id, delta) => {
                let Some(category) = self.stores.pins.category(id) else {
                    return;
                };
                let position = if delta < 0 {
                    category.position.saturating_sub(1) as usize
                } else {
                    category.position as usize + 1
                };
                let result = self.stores.pins.move_category(id, position);
                self.finish_pin_mutation(result);
            }
            UiAction::DeleteCategory(id) => {
                let result = self.stores.pins.delete_category(id).map(|_| ());
                self.finish_pin_mutation(result);
                self.managed_category = GENERAL_CATEGORY_ID;
                self.category_name_edit = "General".to_string();
            }
            UiAction::ClearHistory => {
                self.stores.history.clear();
                match self.stores.save_history() {
                    Ok(()) => {
                        self.status = Some("History cleared; pins were preserved".to_string())
                    }
                    Err(error) => self.status = Some(error.to_string()),
                }
                self.confirm_clear = false;
            }
            UiAction::Hide => self.set_visible(context, false),
            UiAction::Exit => {
                self.exiting = true;
                if let Some(mut listener) = self.listener.take() {
                    let _ = listener.stop();
                }
                context.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    fn finish_pin_mutation(&mut self, result: Result<(), PinError>) {
        match result {
            Ok(()) => {
                if let Err(error) = self.stores.save_pins() {
                    self.status = Some(error.to_string());
                }
            }
            Err(error) => self.status = Some(error.to_string()),
        }
    }

    fn pin_rows(&self) -> Vec<PinRow> {
        self.pin_results
            .iter()
            .filter_map(|id| {
                let pin = self.stores.pins.pin(*id)?;
                let category = self.stores.pins.category(pin.category_id)?;
                Some(PinRow {
                    id: pin.id,
                    label: pin.label.clone(),
                    summary: pin.content.summary(90),
                    kind: pin.content.kind(),
                    category_name: category.name.clone(),
                })
            })
            .collect()
    }

    fn history_rows(&self) -> Vec<HistoryRow> {
        self.history_results
            .iter()
            .filter_map(|id| {
                let entry = self.stores.history.entry(*id)?;
                Some(HistoryRow {
                    id: entry.id,
                    summary: entry.content.summary(100),
                    kind: entry.content.kind(),
                })
            })
            .collect()
    }

    fn show_edit_window(&mut self, context: &Context, actions: &mut Vec<UiAction>) {
        let Some(mut state) = self.editing.clone() else {
            return;
        };
        let mut open = true;
        eframe::egui::Window::new("Pin")
            .open(&mut open)
            .show(context, |ui| {
                ui.label("Label");
                ui.add(TextEdit::singleline(&mut state.label).desired_width(360.0));
                ui.label("Category");
                ui.add(TextEdit::singleline(&mut state.category).desired_width(360.0));
                ui.label("Text content");
                ui.add_enabled(
                    state.content_editable,
                    TextEdit::multiline(&mut state.text)
                        .desired_rows(5)
                        .desired_width(360.0),
                );
                if state.content_editable {
                    ui.label("Editing rich text replaces it with plain text when saved.");
                }
                if state.image_warning {
                    ui.colored_label(
                        self.mapping.colors.accent.to_color32(),
                        "Warning: visible text in images is not scanned for secrets.",
                    );
                }
                if let Some(warning) = &state.warning {
                    ui.colored_label(self.mapping.colors.text.to_color32(), warning);
                    if ui.button("I understand; pin anyway").clicked() {
                        state.allow_sensitive = true;
                        actions.push(UiAction::SaveEdit(state.clone()));
                    }
                } else if ui.button("Save pin").clicked() {
                    actions.push(UiAction::SaveEdit(state.clone()));
                }
            });
        self.editing = if open { Some(state) } else { None };
    }
}

impl App for PopupApp {
    fn update(&mut self, context: &Context, _frame: &mut eframe::Frame) {
        self.apply_theme(context);
        if self.hotkey_pressed.swap(false, Ordering::AcqRel) {
            self.set_visible(context, !self.visible);
        }
        if context.input(|input| input.viewport().close_requested()) && !self.exiting {
            context.send_viewport_cmd(ViewportCommand::CancelClose);
            self.set_visible(context, false);
        }
        if self.next_pressed.swap(false, Ordering::AcqRel) {
            self.paste_next(context);
        }
        self.handle_keys(context);
        if self.visible {
            if self
                .listener
                .as_mut()
                .map(|listener| listener.take_changed())
                .unwrap_or(false)
            {
                self.capture_current();
                self.sync_next_hotkey();
            }
            context.request_repaint_after(Duration::from_millis(100));
        } else {
            return;
        }

        self.pin_results = self.stores.pins.search(&self.query);
        self.history_results = self.stores.history.search(&self.query);
        let pin_rows = self.pin_rows();
        let history_rows = self.history_rows();
        let categories = self.stores.pins.categories().to_vec();
        let mut actions = Vec::new();
        eframe::egui::CentralPanel::default().show(context, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Clipboard");
                ui.label("Local only");
                if ui.button("Pin current").clicked() {
                    actions.push(UiAction::PinCurrent);
                }
                if ui.button("Hide").clicked() {
                    actions.push(UiAction::Hide);
                }
                if ui.button("Exit").clicked() {
                    actions.push(UiAction::Exit);
                }
            });
            ui.horizontal_wrapped(|ui| {
                ComboBox::from_label("Theme")
                    .selected_text(self.theme_preference.label())
                    .show_ui(ui, |ui| {
                        for preference in [
                            PopupThemePreference::System,
                            PopupThemePreference::Light,
                            PopupThemePreference::Dark,
                            PopupThemePreference::HighContrast,
                        ] {
                            ui.selectable_value(
                                &mut self.theme_preference,
                                preference,
                                preference.label(),
                            );
                        }
                    });
                if self
                    .applied_theme
                    .is_some_and(|(_, reduced_motion)| reduced_motion)
                {
                    ui.label("Reduced motion enabled");
                }
            });
            let search = ui.add(
                TextEdit::singleline(&mut self.query)
                    .hint_text("Search pins and history")
                    .desired_width(f32::INFINITY),
            );
            if std::mem::take(&mut self.focus_search) {
                search.request_focus();
            }
            self.search_focused = search.has_focus();
            if search.changed() {
                self.selected = None;
            }
            ui.label("Tab to results, then press 1–9 to paste a visible pin. Enter pastes the selection, Shift+Enter as plain text.");
            ui.horizontal_wrapped(|ui| {
                ui.scope(|ui| {
                    // The kit's faint edge and round corners make an empty box
                    // look like nothing at all.
                    let widgets = &mut ui.visuals_mut().widgets;
                    for state in [&mut widgets.inactive, &mut widgets.hovered, &mut widgets.active] {
                        state.corner_radius = 3.into();
                    }
                    widgets.inactive.bg_stroke = widgets.inactive.fg_stroke;
                    ui.checkbox(&mut self.plain, "Paste as plain text");
                    ui.checkbox(&mut self.queue.collecting, "Collect what I copy")
                        .on_hover_text("Keep this window open and copy several things. Then paste them in order.");
                });
                ui.menu_button("Change text", |ui| {
                    for change in Change::ALL {
                        if ui.button(change.label()).clicked() {
                            actions.push(UiAction::Change(change));
                            ui.close();
                        }
                    }
                })
                .response
                .on_hover_text("Copies a changed version of the chosen item, or of what you copied last.");
                if let Some(next) = self.queue.next() {
                    ui.label(format!(
                        "{} to paste in order. {} pastes the next: {}",
                        self.queue.len(),
                        self.next_words,
                        next.summary(40)
                    ));
                    if ui.button("Stop").clicked() {
                        actions.push(UiAction::StopQueue);
                    }
                }
            });
            if let Some(status) = &self.status {
                ui.label(status);
            }
            ui.separator();
            // Out of the way: sorting pins is rare, and this took half the window.
            self.naming = false;
            ui.collapsing("Categories", |ui| {
            ui.horizontal(|ui| {
                ui.label("New category");
                let name = ui.text_edit_singleline(&mut self.new_category);
                self.naming |= name.has_focus();
                if ui.button("Add").clicked() {
                    actions.push(UiAction::AddCategory(self.new_category.clone()));
                }
            });
            ui.horizontal_wrapped(|ui| {
                let selected = categories
                    .iter()
                    .find(|category| category.id == self.managed_category)
                    .or_else(|| categories.first());
                eframe::egui::ComboBox::from_label("Manage category")
                    .selected_text(selected.map(|category| category.name.as_str()).unwrap_or(""))
                    .show_ui(ui, |ui| {
                        for category in &categories {
                            if ui
                                .selectable_value(
                                    &mut self.managed_category,
                                    category.id,
                                    &category.name,
                                )
                                .changed()
                            {
                                self.category_name_edit = category.name.clone();
                            }
                        }
                    });
                let name = ui.text_edit_singleline(&mut self.category_name_edit);
                self.naming |= name.has_focus();
                if ui.button("Rename").clicked() {
                    actions.push(UiAction::RenameCategory(
                        self.managed_category,
                        self.category_name_edit.clone(),
                    ));
                }
                if ui.button("Up").clicked() {
                    actions.push(UiAction::MoveCategory(self.managed_category, -1));
                }
                if ui.button("Down").clicked() {
                    actions.push(UiAction::MoveCategory(self.managed_category, 1));
                }
                if ui.button("Delete").clicked() {
                    actions.push(UiAction::DeleteCategory(self.managed_category));
                }
            });
            });
            ui.separator();
            // Room for Clear history, which a long list would push out of the window.
            let list_height = (ui.available_height() - 64.0).max(80.0);
            ScrollArea::vertical().max_height(list_height).show(ui, |ui| {
                ui.heading("Pinned");
                for (index, row) in pin_rows.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(row.category_name.as_str());
                        let selection = Selection::Pin(row.id);
                        if ui
                            .add(Button::selectable(
                                self.selected == Some(selection),
                                format!("{} [{}] {}", index + 1, row.kind, row.label),
                            ))
                            .clicked()
                        {
                            self.selected = Some(selection);
                            self.search_focused = false;
                        }
                        ui.label(row.summary.as_str());
                        if ui.button("Paste").clicked() {
                            actions.push(UiAction::PastePin(row.id));
                        }
                        if ui.button("Queue").clicked() {
                            actions.push(UiAction::Queue(selection));
                        }
                        if ui.button("Edit").clicked() {
                            actions.push(UiAction::EditPin(row.id));
                        }
                        if ui.button("↑").clicked() {
                            actions.push(UiAction::MovePin(row.id, -1));
                        }
                        if ui.button("↓").clicked() {
                            actions.push(UiAction::MovePin(row.id, 1));
                        }
                        if self.confirm_delete == Some(row.id) {
                            if ui.button("Delete for good").clicked() {
                                actions.push(UiAction::DeletePin(row.id));
                                self.confirm_delete = None;
                            }
                            if ui.button("Keep").clicked() {
                                self.confirm_delete = None;
                            }
                        } else if ui.button("Delete").clicked() {
                            self.confirm_delete = Some(row.id);
                        }
                    });
                    ui.separator();
                }
                ui.heading("History");
                for row in &history_rows {
                    ui.horizontal(|ui| {
                        let selection = Selection::History(row.id);
                        if ui
                            .add(Button::selectable(
                                self.selected == Some(selection),
                                format!("[{}] {}", row.kind, row.summary),
                            ))
                            .clicked()
                        {
                            self.selected = Some(selection);
                            self.search_focused = false;
                        }
                        if ui.button("Paste").clicked() {
                            actions.push(UiAction::PasteHistory(row.id));
                        }
                        if ui.button("Queue").clicked() {
                            actions.push(UiAction::Queue(selection));
                        }
                        if ui.button("Pin").clicked() {
                            actions.push(UiAction::NewPin(row.id));
                        }
                    });
                }
            });
            ui.separator();
            if self.confirm_clear {
                ui.horizontal(|ui| {
                    ui.label("Clear all history? Pins stay.");
                    if ui.button("Clear for good").clicked() {
                        actions.push(UiAction::ClearHistory);
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm_clear = false;
                    }
                });
            } else if ui.button("Clear history").clicked() {
                self.confirm_clear = true;
            }
        });
        self.show_edit_window(context, &mut actions);
        for action in actions {
            self.handle_action(context, action);
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(mut listener) = self.listener.take() {
            let _ = listener.stop();
        }
        if let Some(pasting) = self.pasting.take() {
            let _ = pasting.join();
        }
    }
}

fn edited_content(
    original: &ClipboardContent,
    text: &str,
    content_editable: bool,
) -> ClipboardContent {
    if !content_editable {
        return original.clone();
    }
    match original {
        ClipboardContent::Text(current) if current == text => original.clone(),
        ClipboardContent::RichText(rich) if rich.plain_text == text => original.clone(),
        _ => ClipboardContent::Text(text.to_string()),
    }
}

fn unix_time_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
