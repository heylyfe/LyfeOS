#![allow(unsafe_code)]

use design_tokens::ui::win32::smooth::{inset, mix, round_box};
use design_tokens::ui::win32::{self, AppClass, Brushes, IconKind};
use design_tokens::ui::Metrics;
use design_tokens::{Rgb, TokenSet};
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Dwm as dwm;
use windows_sys::Win32::Graphics::Gdi as gdi;
use windows_sys::Win32::UI::Controls as controls;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse as keys;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging as ui;
use workspaces_app::{
    apply_setup, blank_workspace, capture_current, free_name, undo_setup, SavedSetup, SetupStore,
};
use workspaces_core::{DenyList, Desktop, History, WindowsDesktop, Workspace};

const CLASS: &str = "LyfeOS.Workspaces.Window";
const WIDTH: i32 = 960;
const HEIGHT: i32 = 820;
const SMALLEST: (i32, i32) = (820, 780);
const WM_PICK: u32 = ui::WM_APP + 1;
const CARD_SUBCLASS: usize = 1;
const EM_SETLIMITTEXT: u32 = 0xC5;

const IDC_NEW: i32 = 100;
const IDC_CAPTURE: i32 = 101;
const IDC_UNDO: i32 = 102;
const IDC_CARDS: i32 = 103;
const IDC_NAME: i32 = 104;
const IDC_RENAME: i32 = 105;
const IDC_EDITOR: i32 = 106;
const IDC_SAVE: i32 = 107;
const IDC_DELETE: i32 = 108;
const IDC_RESULTS: i32 = 109;
const IDC_TITLE: i32 = 110;
const IDC_INTRO: i32 = 111;
const IDC_CARDS_LABEL: i32 = 112;
const IDC_NAME_LABEL: i32 = 113;
const IDC_EDITOR_LABEL: i32 = 114;
const IDC_RESULTS_LABEL: i32 = 115;

struct State {
    hwnd: HWND,
    store: SetupStore,
    setups: Vec<SavedSetup>,
    selected: Option<usize>,
    desktop: WindowsDesktop,
    deny: DenyList,
    history: History,
    filling: bool,
    new: HWND,
    capture: HWND,
    undo: HWND,
    cards: HWND,
    name: HWND,
    rename: HWND,
    editor: HWND,
    save: HWND,
    delete: HWND,
    results: HWND,
    title: HWND,
    intro: HWND,
    cards_label: HWND,
    name_label: HWND,
    editor_label: HWND,
    results_label: HWND,
    name_panel: RECT,
    editor_panel: RECT,
    results_panel: RECT,
    brushes: Brushes,
    font: gdi::HFONT,
    bold_font: gdi::HFONT,
    small_font: gdi::HFONT,
    title_font: gdi::HFONT,
}

pub fn run() -> Result<(), String> {
    let class_name = win32::wide(CLASS);
    let existing = unsafe { ui::FindWindowW(class_name.as_ptr(), null()) };
    if !existing.is_null() {
        unsafe {
            ui::ShowWindow(existing, ui::SW_RESTORE);
            ui::SetForegroundWindow(existing);
        }
        return Ok(());
    }
    let store = SetupStore::new(SetupStore::default_path()?);
    let class = AppClass::register(CLASS, IconKind::Workspaces, Some(window_proc))?;
    class.create(
        "Workspaces",
        WIDTH,
        HEIGHT,
        &store as *const SetupStore as *const c_void,
    )?;
    win32::message_loop()
}

impl State {
    fn create(hwnd: HWND, store: &SetupStore) -> Result<Box<Self>, String> {
        let label = |id, text: &str| win32::static_control(hwnd, id, text, 0, 0, 1, 1);
        let button = |id, text: &str| win32::button(hwnd, id, text, 0, 0, 1, 1);
        let intro = label(
            IDC_INTRO,
            "Click a card or press Enter to open it. Arrow keys only move the selection.",
        );
        let new = button(IDC_NEW, "New setup");
        let capture = button(IDC_CAPTURE, "Save current windows");
        let undo = button(IDC_UNDO, "Undo");
        let cards_label = label(IDC_CARDS_LABEL, "My setups");
        let cards = win32::control(
            hwnd,
            IDC_CARDS,
            "ListBox",
            "My setups",
            ui::WS_CHILD
                | ui::WS_VISIBLE
                | ui::WS_TABSTOP
                | ui::WS_VSCROLL
                | (ui::LBS_NOTIFY
                    | ui::LBS_NOINTEGRALHEIGHT
                    | ui::LBS_OWNERDRAWFIXED
                    | ui::LBS_HASSTRINGS) as u32,
            0,
            0,
            1,
            1,
        );
        if cards.is_null()
            || unsafe { SetWindowSubclass(cards, Some(card_proc), CARD_SUBCLASS, 0) } == 0
        {
            return Err("Could not make the setup cards clickable".to_owned());
        }
        let name_label = label(IDC_NAME_LABEL, "Name");
        let name = win32::control(
            hwnd,
            IDC_NAME,
            "Edit",
            "",
            ui::WS_CHILD | ui::WS_VISIBLE | ui::WS_TABSTOP | ui::ES_AUTOHSCROLL as u32,
            0,
            0,
            1,
            1,
        );
        let rename = button(IDC_RENAME, "Rename");
        let editor_label = label(IDC_EDITOR_LABEL, "Setup TOML");
        let editor = win32::control(
            hwnd,
            IDC_EDITOR,
            "Edit",
            "",
            ui::WS_CHILD
                | ui::WS_VISIBLE
                | ui::WS_TABSTOP
                | ui::WS_VSCROLL
                | (ui::ES_MULTILINE | ui::ES_AUTOVSCROLL | ui::ES_WANTRETURN) as u32,
            0,
            0,
            1,
            1,
        );
        let save = button(IDC_SAVE, "Save edits");
        let delete = button(IDC_DELETE, "Delete");
        let results_label = label(IDC_RESULTS_LABEL, "Results");
        let results = win32::control(
            hwnd,
            IDC_RESULTS,
            "Edit",
            "",
            ui::WS_CHILD
                | ui::WS_VISIBLE
                | ui::WS_VSCROLL
                | (ui::ES_MULTILINE | ui::ES_AUTOVSCROLL | ui::ES_READONLY) as u32,
            0,
            0,
            1,
            1,
        );
        let title = win32::static_control(hwnd, IDC_TITLE, "Workspaces", 0, 0, 1, 1);
        for (control, limit) in [(name, 80), (editor, 1024 * 1024)] {
            unsafe {
                ui::SendMessageW(control, EM_SETLIMITTEXT, limit, 0);
            }
        }
        let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
        let metrics = Metrics::standard();
        let mut state = Box::new(Self {
            hwnd,
            store: store.clone(),
            setups: Vec::new(),
            selected: None,
            desktop: WindowsDesktop::new(),
            deny: DenyList::default(),
            history: History::default(),
            filling: false,
            new,
            capture,
            undo,
            cards,
            name,
            rename,
            editor,
            save,
            delete,
            results,
            title,
            intro,
            cards_label,
            name_label,
            editor_label,
            results_label,
            name_panel: RECT::default(),
            editor_panel: RECT::default(),
            results_panel: RECT::default(),
            brushes: Brushes::new(),
            font: win32::create_font(dpi, metrics.font_body, false),
            bold_font: win32::create_font(dpi, metrics.font_body, true),
            small_font: win32::create_font(dpi, metrics.font_small, false),
            title_font: win32::create_font(dpi, metrics.font_title, true),
        });
        state.set_fonts();
        state.refresh_theme();
        Ok(state)
    }

    fn start(&mut self) {
        match self.reload(None) {
            Ok(problems) if problems.is_empty() => {
                if self.setups.is_empty() {
                    self.say("No setups yet. Choose New setup, or arrange your windows and choose Save current windows after creating one.");
                } else {
                    self.say("Click a card or select it and press Enter to apply. Nothing moves until you ask.");
                }
            }
            Ok(problems) => self.say(&problems),
            Err(error) => self.say(&error),
        }
        self.update_buttons();
    }

    fn dpi(&self) -> u32 {
        unsafe { GetDpiForWindow(self.hwnd) }.max(96)
    }

    fn set_fonts(&mut self) {
        let dpi = self.dpi();
        let metrics = Metrics::standard();
        let old = [self.font, self.bold_font, self.small_font, self.title_font];
        self.font = win32::create_font(dpi, metrics.font_body, false);
        self.bold_font = win32::create_font(dpi, metrics.font_body, true);
        self.small_font = win32::create_font(dpi, metrics.font_small, false);
        self.title_font = win32::create_font(dpi, metrics.font_title, true);
        unsafe extern "system" fn child(hwnd: HWND, font: isize) -> i32 {
            win32::set_font(hwnd, font as gdi::HFONT);
            1
        }
        unsafe {
            ui::EnumChildWindows(self.hwnd, Some(child), self.font as isize);
            for font in old {
                gdi::DeleteObject(font);
            }
            ui::SendMessageW(
                self.cards,
                ui::LB_SETITEMHEIGHT,
                0,
                Metrics::scale(124, dpi) as isize,
            );
        }
        win32::set_font(self.title, self.title_font);
        win32::set_font(self.cards_label, self.bold_font);
    }

    fn refresh_theme(&mut self) {
        self.brushes.refresh();
        let dark = i32::from(self.brushes.theme().name == "dark");
        let round = dwm::DWMWCP_ROUND;
        let style = if dark != 0 {
            "DarkMode_Explorer"
        } else {
            "Explorer"
        };
        let style = win32::wide(style);
        unsafe {
            let set = |what: i32, value: *const i32| {
                dwm::DwmSetWindowAttribute(self.hwnd, what as u32, value.cast(), 4);
            };
            set(dwm::DWMWA_USE_IMMERSIVE_DARK_MODE, &dark);
            set(dwm::DWMWA_WINDOW_CORNER_PREFERENCE, &round);
            controls::SetWindowTheme(self.cards, style.as_ptr(), null());
        }
        win32::invalidate_tree(self.hwnd);
    }

    fn chosen(&self) -> Option<&SavedSetup> {
        self.selected.and_then(|index| self.setups.get(index))
    }

    fn say(&self, text: &str) {
        if win32::window_text(self.results) != text {
            win32::set_text(self.results, text);
        }
    }

    fn reload(&mut self, select: Option<&Path>) -> Result<String, String> {
        let loaded = self.store.load()?;
        self.setups = loaded.setups;
        self.selected = select
            .and_then(|path| self.setups.iter().position(|saved| saved.path == path))
            .or((!self.setups.is_empty()).then_some(0));
        self.fill_cards();
        self.show_selected();
        self.update_buttons();
        Ok(loaded.problems.join("\n"))
    }

    fn fill_cards(&mut self) {
        self.filling = true;
        win32::set_text(
            self.cards_label,
            &format!("My setups  ·  {}", self.setups.len()),
        );
        unsafe {
            ui::SendMessageW(self.cards, ui::WM_SETREDRAW, 0, 0);
            ui::SendMessageW(self.cards, ui::LB_RESETCONTENT, 0, 0);
            for saved in &self.setups {
                let text = win32::wide(&format!(
                    "{}, {}",
                    saved.workspace.name,
                    summary(&saved.workspace)
                ));
                ui::SendMessageW(self.cards, ui::LB_ADDSTRING, 0, text.as_ptr() as isize);
            }
            ui::SendMessageW(
                self.cards,
                ui::LB_SETCURSEL,
                self.selected.unwrap_or(usize::MAX),
                0,
            );
            ui::SendMessageW(self.cards, ui::WM_SETREDRAW, 1, 0);
            gdi::InvalidateRect(self.cards, null(), 1);
        }
        self.filling = false;
    }

    fn show_selected(&mut self) {
        let chosen = self.chosen().cloned();
        if let Some(saved) = chosen {
            win32::set_text(self.name, &saved.workspace.name);
            win32::set_text(self.editor, &saved.workspace.to_toml());
        } else {
            win32::set_text(self.name, "");
            win32::set_text(self.editor, "");
        }
        self.update_buttons();
        unsafe {
            gdi::InvalidateRect(self.cards, null(), 0);
        }
    }

    fn update_buttons(&self) {
        let chosen = self.chosen().is_some();
        enable(self.new, true);
        enable(self.capture, chosen);
        enable(self.undo, !self.history.is_empty());
        enable(self.rename, chosen);
        enable(self.save, chosen);
        enable(self.delete, chosen);
    }

    fn changed(&mut self, select: Option<PathBuf>, success: String) {
        match self.reload(select.as_deref()) {
            Ok(problems) if problems.is_empty() => self.say(&success),
            Ok(problems) => self.say(&format!("{success}\n{problems}")),
            Err(error) => self.say(&format!(
                "{success}\nCould not refresh the setup list: {error}"
            )),
        }
    }

    fn selected_from_list(&mut self) {
        if self.filling {
            return;
        }
        self.selected = selected(self.cards);
        self.show_selected();
        if let Some(saved) = self.chosen() {
            self.say(&format!(
                "Selected {}. Click the card again or press Enter to apply it.",
                saved.workspace.name
            ));
        }
    }

    fn pick(&mut self, index: usize) {
        if index >= self.setups.len() {
            return;
        }
        self.selected = Some(index);
        select(self.cards, Some(index));
        self.show_selected();
        self.apply();
    }

    fn apply(&mut self) {
        let Some(saved) = self.chosen().cloned() else {
            return;
        };
        let message = apply_setup(
            &mut self.desktop,
            &mut self.history,
            &saved.workspace,
            &self.deny,
        )
        .unwrap_or_else(|error| error);
        self.say(&message);
        self.update_buttons();
    }

    fn undo(&mut self) {
        let message = undo_setup(&mut self.desktop, &mut self.history, &self.deny);
        self.say(&message);
        self.update_buttons();
    }

    fn new_setup(&mut self) {
        let name = free_name(self.setups.iter().map(|saved| saved.workspace.name.clone()));
        let result = self
            .desktop
            .monitors()
            .map_err(|error| error.to_string())
            .and_then(|monitors| blank_workspace(&name, &monitors))
            .and_then(|workspace| self.store.create(&workspace));
        match result {
            Ok(saved) => {
                let message = format!(
                    "Created {}. Edit its TOML or choose Save current windows.",
                    saved.workspace.name
                );
                self.changed(Some(saved.path), message);
                win32::focus(self.name);
            }
            Err(error) => self.say(&format!("Could not create the setup: {error}")),
        }
    }

    fn capture(&mut self) {
        let Some(saved) = self.chosen().cloned() else {
            return;
        };
        let question = format!(
            "Replace {}'s monitors and app rules with the windows as they are now?\n\nIts name, hotkey and automatic-apply choice are kept.",
            saved.workspace.name
        );
        if !self.ask(&question) {
            return;
        }
        let result = capture_current(&self.desktop, &saved.workspace, &self.deny)
            .and_then(|workspace| self.store.save(&saved.path, &workspace));
        match result {
            Ok(saved) => {
                let message = format!(
                    "Saved the current windows to {}: {} app rule(s).",
                    saved.workspace.name,
                    saved.workspace.rules.len()
                );
                self.changed(Some(saved.path), message);
            }
            Err(error) => self.say(&error),
        }
    }

    fn rename(&mut self) {
        let Some(saved) = self.chosen().cloned() else {
            return;
        };
        let name = win32::window_text(self.name);
        match self.store.rename(&saved, &name) {
            Ok(renamed) => {
                let message = format!("Renamed the setup to {}.", renamed.workspace.name);
                self.changed(Some(renamed.path), message);
            }
            Err(error) => {
                self.say(&error);
                win32::focus(self.name);
            }
        }
    }

    fn save_edits(&mut self) {
        let Some(saved) = self.chosen().cloned() else {
            return;
        };
        let text = win32::window_text(self.editor);
        let result = Workspace::from_toml(&text)
            .map_err(|error| format!("Could not save edits: {error}. Nothing changed."))
            .and_then(|workspace| self.store.save(&saved.path, &workspace));
        match result {
            Ok(saved) => {
                let message = format!("Saved edits to {}.", saved.workspace.name);
                self.changed(Some(saved.path), message);
            }
            Err(error) => self.say(&error),
        }
    }

    fn delete(&mut self) {
        let Some(saved) = self.chosen().cloned() else {
            return;
        };
        let question = format!(
            "Delete {}?\n\nThis removes its setup file. Your app windows are not changed.",
            saved.workspace.name
        );
        if !self.ask(&question) {
            return;
        }
        match self.store.delete(&saved) {
            Ok(()) => self.changed(
                None,
                format!(
                    "Deleted {}. Its app windows were not changed.",
                    saved.workspace.name
                ),
            ),
            Err(error) => self.say(&error),
        }
    }

    fn ask(&self, question: &str) -> bool {
        let question = win32::wide(question);
        let title = win32::wide("Workspaces");
        unsafe {
            ui::MessageBoxW(
                self.hwnd,
                question.as_ptr(),
                title.as_ptr(),
                ui::MB_YESNO | ui::MB_DEFBUTTON2 | ui::MB_ICONQUESTION,
            ) == ui::IDYES
        }
    }

    fn command(&mut self, id: i32, notification: u32) {
        match (id, notification) {
            (IDC_CARDS, ui::LBN_SELCHANGE) => self.selected_from_list(),
            (1, _) => {
                let focus = unsafe { keys::GetFocus() };
                if focus == self.cards {
                    self.apply();
                } else if focus == self.name {
                    self.rename();
                }
            }
            (IDC_NEW, ui::BN_CLICKED) => self.new_setup(),
            (IDC_CAPTURE, ui::BN_CLICKED) => self.capture(),
            (IDC_UNDO, ui::BN_CLICKED) => self.undo(),
            (IDC_RENAME, ui::BN_CLICKED) => self.rename(),
            (IDC_SAVE, ui::BN_CLICKED) => self.save_edits(),
            (IDC_DELETE, ui::BN_CLICKED) => self.delete(),
            _ => {}
        }
    }

    fn layout(&mut self) {
        let mut client = RECT::default();
        unsafe {
            ui::GetClientRect(self.hwnd, &mut client);
        }
        if client.right == 0 {
            return;
        }
        let dpi = self.dpi();
        let px = |value| Metrics::scale(value, dpi);
        let (edge, gap) = (px(16), px(8));
        let width = client.right - 2 * edge;
        place(self.title, edge + px(48), px(10), width - px(48), px(34));
        place(self.intro, edge + px(48), px(44), width - px(48), px(24));
        let mut y = px(76);
        place(self.new, edge, y, px(120), px(36));
        place(self.capture, edge + px(128), y, px(180), px(36));
        place(self.undo, edge + px(316), y, px(100), px(36));
        y += px(52);
        let cards_height = (client.bottom / 3).clamp(px(176), px(248));
        place(self.cards_label, edge, y, width, px(24));
        place(self.cards, edge, y + px(24), width, cards_height);
        y += px(24) + cards_height + px(16);

        let rename_x = client.right - edge - px(96);
        self.name_panel = RECT {
            left: edge - px(8),
            top: y - px(8),
            right: rename_x - px(8),
            bottom: y + px(40),
        };
        place(self.name_label, edge + px(8), y, px(48), px(32));
        let name_x = edge + px(64);
        place(
            self.name,
            name_x,
            y,
            self.name_panel.right - px(12) - name_x,
            px(32),
        );
        place(self.rename, rename_x, y, px(96), px(32));

        y += px(48);
        let editor_y = y + px(24);
        let results_height = px(72);
        let results_y = client.bottom - edge - results_height;
        self.results_panel = RECT {
            left: edge - px(8),
            top: results_y - px(32),
            right: client.right - edge + px(8),
            bottom: client.bottom - edge + px(8),
        };
        let actions_y = self.results_panel.top - gap - px(36);
        self.editor_panel = RECT {
            left: edge - px(8),
            top: y - px(8),
            right: client.right - edge + px(8),
            bottom: actions_y - px(8),
        };
        place(self.editor_label, edge + px(8), y, width - px(16), px(24));
        place(
            self.editor,
            edge + px(8),
            editor_y,
            width - px(16),
            (self.editor_panel.bottom - px(8) - editor_y).max(px(48)),
        );
        place(self.save, edge, actions_y, px(120), px(36));
        place(self.delete, edge + px(128), actions_y, px(96), px(36));
        place(
            self.results_label,
            edge + px(8),
            results_y - px(24),
            width - px(16),
            px(24),
        );
        place(
            self.results,
            edge + px(8),
            results_y,
            width - px(16),
            results_height,
        );
        win32::invalidate_tree(self.hwnd);
    }

    fn draw_item(&self, item: &controls::DRAWITEMSTRUCT) {
        let dpi = self.dpi();
        if item.CtlType == controls::ODT_BUTTON {
            let primary = matches!(item.CtlID as i32, IDC_NEW | IDC_SAVE)
                && item.itemState & controls::ODS_DISABLED == 0;
            win32::draw_button(item, &self.brushes, dpi, primary, false);
            return;
        }
        if item.hwndItem != self.cards {
            return;
        }
        let theme = self.brushes.theme();
        win32::fill_rect(item.hDC, &item.rcItem, theme.background);
        if item.itemID == u32::MAX {
            let rectangle = design_tokens::ui::Rect {
                left: item.rcItem.left,
                top: item.rcItem.top,
                right: item.rcItem.right,
                bottom: item.rcItem.bottom,
            };
            win32::draw_empty_state_with_theme(
                item.hDC,
                rectangle,
                IconKind::Workspaces,
                "No setups yet",
                "Choose New setup to create your first window layout.",
                theme,
                dpi,
            );
            return;
        }
        let index = item.itemID as usize;
        let Some(saved) = self.setups.get(index) else {
            return;
        };
        self.draw_card(item, saved, index);
    }

    fn draw_card(&self, item: &controls::DRAWITEMSTRUCT, saved: &SavedSetup, index: usize) {
        let theme = self.brushes.theme();
        let dpi = self.dpi();
        let px = |value| Metrics::scale(value, dpi);
        let selected = self.selected == Some(index);
        let focused = item.itemState & controls::ODS_FOCUS != 0;
        let card = RECT {
            left: item.rcItem.left + px(4),
            top: item.rcItem.top + px(4),
            right: item.rcItem.right - px(4),
            bottom: item.rcItem.bottom - px(4),
        };
        let edge = if focused {
            theme.focus_ring
        } else if selected {
            theme.accent
        } else {
            theme.border
        };
        round_box(
            item.hDC,
            card,
            px(16),
            px(if focused || selected { 2 } else { 1 }),
            theme.surface,
            edge,
            theme.background,
        );
        if selected {
            win32::fill_rect(
                item.hDC,
                &RECT {
                    left: card.left,
                    top: card.top + px(16),
                    right: card.left + px(4),
                    bottom: card.top + px(44),
                },
                theme.accent,
            );
        }
        let preview = RECT {
            left: card.left + px(16),
            top: card.top + (card.bottom - card.top - px(56)) / 2,
            right: card.left + px(96),
            bottom: card.top + (card.bottom - card.top + px(56)) / 2,
        };
        self.draw_layout_preview(item.hDC, preview, &saved.workspace, index);
        let left = preview.right + px(16);
        let right = card.right - px(96);
        draw_text(
            item.hDC,
            RECT {
                left,
                top: card.top + px(10),
                right,
                bottom: card.top + px(40),
            },
            &saved.workspace.name,
            self.title_font,
            theme.text,
            gdi::DT_LEFT,
        );
        draw_text(
            item.hDC,
            RECT {
                left,
                top: card.top + px(42),
                right,
                bottom: card.top + px(62),
            },
            &summary(&saved.workspace),
            self.small_font,
            theme.text_muted,
            gdi::DT_LEFT,
        );
        let hint = saved
            .workspace
            .hotkey
            .clone()
            .unwrap_or_else(|| "Click to apply".to_owned());
        draw_text(
            item.hDC,
            RECT {
                left,
                top: card.top + px(66),
                right,
                bottom: card.top + px(86),
            },
            &hint,
            self.small_font,
            if saved.workspace.hotkey.is_some() {
                theme.accent
            } else {
                theme.text_muted
            },
            gdi::DT_LEFT,
        );
        draw_text(
            item.hDC,
            RECT {
                left: card.right - px(88),
                top: card.top + px(42),
                right: card.right - px(16),
                bottom: card.top + px(66),
            },
            "Open →",
            self.bold_font,
            theme.accent,
            gdi::DT_RIGHT,
        );
    }

    fn draw_layout_preview(
        &self,
        hdc: gdi::HDC,
        rectangle: RECT,
        workspace: &Workspace,
        index: usize,
    ) {
        let theme = self.brushes.theme();
        let dpi = self.dpi();
        let px = |value| Metrics::scale(value, dpi);
        let name = ["sky", "lavender", "mint", "sakura"][index % 4];
        let pastel = TokenSet::embedded()
            .palette_color(name)
            .unwrap_or(theme.surface_raised);
        let pastel = if theme.name == "light" {
            pastel
        } else {
            mix(pastel, theme.surface, 0.65)
        };
        round_box(
            hdc,
            rectangle,
            px(8),
            px(1),
            pastel,
            theme.border,
            theme.surface,
        );
        let inner = inset(rectangle, px(6));
        let Some(slot) = workspace.monitors.first() else {
            return;
        };
        let width = inner.right - inner.left;
        let height = inner.bottom - inner.top;
        for (zone_index, zone) in slot.layout.zones().iter().take(6).enumerate() {
            let zone_rect = RECT {
                left: inner.left + (zone.left * f64::from(width)).round() as i32,
                top: inner.top + (zone.top * f64::from(height)).round() as i32,
                right: inner.left + (zone.right * f64::from(width)).round() as i32,
                bottom: inner.top + (zone.bottom * f64::from(height)).round() as i32,
            };
            let first = zone_index == 0;
            round_box(
                hdc,
                zone_rect,
                px(2),
                px(1),
                if first { theme.accent } else { theme.surface },
                if first { theme.accent } else { theme.border },
                pastel,
            );
        }
    }

    fn colors(&self, hdc: gdi::HDC, hwnd: HWND, message: u32) -> isize {
        let theme = self.brushes.theme();
        let paneled = [
            self.name,
            self.editor,
            self.results,
            self.name_label,
            self.editor_label,
            self.results_label,
        ]
        .contains(&hwnd);
        let text = if message == ui::WM_CTLCOLOREDIT
            || [self.cards, self.cards_label, self.title, self.results].contains(&hwnd)
        {
            theme.text
        } else {
            theme.text_muted
        };
        let behind = if paneled {
            theme.surface
        } else {
            theme.background
        };
        unsafe {
            gdi::SetTextColor(hdc, design_tokens::ui::colorref(text));
            gdi::SetBkColor(hdc, design_tokens::ui::colorref(behind));
            gdi::SetDCBrushColor(hdc, design_tokens::ui::colorref(behind));
            gdi::GetStockObject(gdi::DC_BRUSH) as isize
        }
    }

    fn paint_background(&self, hdc: gdi::HDC) {
        let mut client = RECT::default();
        unsafe {
            ui::GetClientRect(self.hwnd, &mut client);
        }
        let theme = self.brushes.theme();
        let dpi = self.dpi();
        let px = |value| Metrics::scale(value, dpi);
        win32::fill_rect(hdc, &client, theme.background);
        win32::fill_rect(
            hdc,
            &RECT {
                left: 0,
                top: px(72),
                right: client.right,
                bottom: px(73),
            },
            theme.border,
        );
        win32::fill_rect(
            hdc,
            &RECT {
                left: px(16),
                top: px(72),
                right: px(72),
                bottom: px(74),
            },
            theme.accent,
        );
        for panel in [self.name_panel, self.editor_panel, self.results_panel] {
            round_box(
                hdc,
                panel,
                px(12),
                px(1),
                theme.surface,
                theme.border,
                theme.background,
            );
        }
    }

    fn paint_logo(&self) {
        unsafe {
            let mut paint = gdi::PAINTSTRUCT::default();
            let hdc = gdi::BeginPaint(self.hwnd, &mut paint);
            let size = Metrics::scale(40, self.dpi());
            let icon = win32::app_icon(IconKind::Workspaces, size);
            if !icon.is_null() {
                ui::DrawIconEx(
                    hdc,
                    Metrics::scale(16, self.dpi()),
                    Metrics::scale(10, self.dpi()),
                    icon,
                    size,
                    size,
                    0,
                    null_mut(),
                    ui::DI_NORMAL,
                );
                ui::DestroyIcon(icon);
            }
            gdi::EndPaint(self.hwnd, &paint);
        }
    }
}

impl Drop for State {
    fn drop(&mut self) {
        unsafe {
            for font in [self.font, self.bold_font, self.small_font, self.title_font] {
                gdi::DeleteObject(font);
            }
        }
    }
}

fn draw_text(
    hdc: gdi::HDC,
    mut rectangle: RECT,
    value: &str,
    font: gdi::HFONT,
    color: Rgb,
    align: u32,
) {
    let text: Vec<u16> = value.encode_utf16().collect();
    if text.is_empty() {
        return;
    }
    unsafe {
        let old = gdi::SelectObject(hdc, font);
        gdi::SetBkMode(hdc, gdi::TRANSPARENT as i32);
        gdi::SetTextColor(hdc, design_tokens::ui::colorref(color));
        gdi::DrawTextW(
            hdc,
            text.as_ptr(),
            text.len() as i32,
            &mut rectangle,
            align | gdi::DT_VCENTER | gdi::DT_SINGLELINE | gdi::DT_END_ELLIPSIS | gdi::DT_NOPREFIX,
        );
        gdi::SelectObject(hdc, old);
    }
}

fn summary(workspace: &Workspace) -> String {
    let zones: usize = workspace
        .monitors
        .iter()
        .map(|monitor| monitor.layout.zone_count())
        .sum();
    let count =
        |value: usize, word: &str| format!("{value} {word}{}", if value == 1 { "" } else { "s" });
    format!(
        "{} · {} · {}",
        count(workspace.monitors.len(), "monitor"),
        count(zones, "zone"),
        count(workspace.rules.len(), "app")
    )
}

unsafe extern "system" fn card_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    _: usize,
    _: usize,
) -> isize {
    let result = DefSubclassProc(hwnd, message, wparam, lparam);
    if message == ui::WM_LBUTTONUP {
        let at = ui::SendMessageW(hwnd, ui::LB_ITEMFROMPOINT, 0, lparam);
        let chosen = ui::SendMessageW(hwnd, ui::LB_GETCURSEL, 0, 0);
        if at >> 16 == 0 && at == chosen && chosen >= 0 {
            ui::PostMessageW(ui::GetParent(hwnd), WM_PICK, chosen as usize, 0);
        }
    }
    result
}

fn place(hwnd: HWND, x: i32, y: i32, width: i32, height: i32) {
    unsafe {
        ui::MoveWindow(hwnd, x, y, width.max(1), height.max(1), 1);
    }
}

fn enable(hwnd: HWND, enabled: bool) {
    unsafe {
        if !enabled && keys::GetFocus() == hwnd {
            let next = ui::GetNextDlgTabItem(ui::GetParent(hwnd), hwnd, 0);
            win32::focus(next);
        }
        if (keys::IsWindowEnabled(hwnd) != 0) != enabled {
            keys::EnableWindow(hwnd, i32::from(enabled));
        }
    }
}

fn selected(list: HWND) -> Option<usize> {
    usize::try_from(unsafe { ui::SendMessageW(list, ui::LB_GETCURSEL, 0, 0) }).ok()
}

fn select(list: HWND, at: Option<usize>) {
    unsafe {
        ui::SendMessageW(list, ui::LB_SETCURSEL, at.unwrap_or(usize::MAX), 0);
    }
}

unsafe fn state<'a>(window: HWND) -> Option<&'a mut State> {
    (ui::GetWindowLongPtrW(window, ui::GWLP_USERDATA) as *mut State).as_mut()
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    if message == ui::WM_CREATE {
        let create = &*(lparam as *const ui::CREATESTRUCTW);
        let store = &*(create.lpCreateParams as *const SetupStore);
        return match State::create(hwnd, store) {
            Ok(mut new) => {
                new.start();
                ui::SetWindowLongPtrW(hwnd, ui::GWLP_USERDATA, Box::into_raw(new) as isize);
                0
            }
            Err(error) => {
                win32::show_error(hwnd, &error);
                -1
            }
        };
    }
    let Some(state) = state(hwnd) else {
        return ui::DefWindowProcW(hwnd, message, wparam, lparam);
    };
    match message {
        ui::WM_SIZE => state.layout(),
        ui::WM_GETMINMAXINFO => {
            let info = &mut *(lparam as *mut ui::MINMAXINFO);
            let dpi = GetDpiForWindow(hwnd).max(96);
            info.ptMinTrackSize.x = Metrics::scale(SMALLEST.0, dpi);
            info.ptMinTrackSize.y = Metrics::scale(SMALLEST.1, dpi);
        }
        ui::WM_DPICHANGED => {
            let suggested = &*(lparam as *const RECT);
            state.set_fonts();
            ui::SetWindowPos(
                hwnd,
                null_mut(),
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                ui::SWP_NOZORDER | ui::SWP_NOACTIVATE,
            );
            state.layout();
        }
        ui::WM_SETFOCUS => win32::focus(state.cards),
        WM_PICK => state.pick(wparam),
        ui::WM_COMMAND => state.command((wparam & 0xFFFF) as i32, (wparam >> 16) as u32),
        ui::WM_DRAWITEM => {
            state.draw_item(&*(lparam as *const controls::DRAWITEMSTRUCT));
            return 1;
        }
        ui::WM_CTLCOLOREDIT | ui::WM_CTLCOLORSTATIC | ui::WM_CTLCOLORLISTBOX => {
            return state.colors(wparam as gdi::HDC, lparam as HWND, message);
        }
        ui::WM_ERASEBKGND => {
            state.paint_background(wparam as gdi::HDC);
            return 1;
        }
        ui::WM_PAINT => state.paint_logo(),
        ui::WM_SETTINGCHANGE | ui::WM_THEMECHANGED => state.refresh_theme(),
        ui::WM_CLOSE => {
            ui::DestroyWindow(hwnd);
        }
        ui::WM_DESTROY => ui::PostQuitMessage(0),
        ui::WM_NCDESTROY => {
            RemoveWindowSubclass(state.cards, Some(card_proc), CARD_SUBCLASS);
            ui::SetWindowLongPtrW(hwnd, ui::GWLP_USERDATA, 0);
            drop(Box::from_raw(state as *mut State));
            return ui::DefWindowProcW(hwnd, message, wparam, lparam);
        }
        _ => return ui::DefWindowProcW(hwnd, message, wparam, lparam),
    }
    0
}
