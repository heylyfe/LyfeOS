//! "Set up coding": tick the tools, and WinGet installs all of them in one go.
//! It is the wall of cards again, with a tick on each and a head of its own.

use super::grid::{rect, MARGIN};
use super::paint::{Font, CARD_ICON};
use super::{look_here, post, put, Entry, News, Shelf, State, BACK, CREATE_NEW_CONSOLE, GET};
use crate::linux::Linux;
use crate::store::coding::{self, Tool, LINUX};
use crate::store::shelves::{self, KINDS};
use design_tokens::ui::win32::canvas::{Canvas, LEFT};
use design_tokens::ui::win32::{self};
use std::os::windows::process::CommandExt;
use std::process::Command;
use windows_sys::Win32::Foundation::{HWND, RECT};

/// In 96-DPI pixels.
const TITLE: i32 = 58;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

impl State {
    /// Whether the large panel is the one that leads here.
    pub fn leads_to_coding(&self) -> bool {
        let kind = self.tab.checked_sub(1).and_then(|kind| KINDS.get(kind));
        let code = kind.is_some_and(|kind| kind.name == "Code");
        code && !self.coding && self.query.is_empty() && !self.catalog.apps.is_empty()
    }

    pub fn show_coding(&mut self, shown: bool) {
        self.coding = shown;
        self.linux = Linux::read();
        self.start_over();
        win32::focus(self.wall_window);
    }

    /// Only what WinGet still lists.
    pub fn coding_shelves(&self) -> Vec<Shelf> {
        let shelf = |(title, tools): &(&str, &[Tool])| Shelf {
            title: (*title).into(),
            entries: tools
                .iter()
                .filter_map(|tool| self.catalog.find(tool.id).map(Entry::App))
                .collect(),
        };
        coding::SHELVES.iter().map(shelf).collect()
    }

    /// The ticked ones that this PC lacks, in the order of installing.
    fn wanted_tools(&self) -> Vec<&'static Tool> {
        coding::all()
            .filter(|tool| self.is_ticked(tool.id) && !self.has_tool(tool.id))
            .filter(|tool| self.catalog.find(tool.id).is_some())
            .collect()
    }

    pub fn is_ticked(&self, id: &str) -> bool {
        // Until the restart there is nothing more to do for Linux.
        self.ticked.contains(id) && !(id == LINUX && self.linux.restart)
    }

    /// WinGet sees only the part of Windows that Linux runs in.
    pub fn has_tool(&self, id: &str) -> bool {
        if id == LINUX {
            self.linux.is_here()
        } else {
            self.is_here(id)
        }
    }

    /// The few words on a tool's card.
    pub fn tool_words(&self, id: &str) -> &'static str {
        match &self.linux {
            linux if id == LINUX && linux.is_ours() => "Press to remove it",
            linux if id == LINUX && linux.restart => "Restart the PC to go on",
            linux if id == LINUX && !linux.is_here() && self.is_here(id) => {
                "Windows is ready for it"
            }
            linux if id == LINUX && !linux.is_here() => "Ubuntu, for server tools",
            _ => shelves::words(id).unwrap_or_default(),
        }
    }

    pub fn tick(&mut self, id: &str) {
        if id == LINUX && self.linux.is_ours() {
            return self.remove_linux();
        }
        if id == LINUX && self.linux.restart {
            return;
        }
        let Some(tool) = coding::find(id).filter(|_| !self.has_tool(id) && self.is_idle()) else {
            return;
        };
        coding::toggle(&mut self.ticked, tool.id);
        self.coding_note = None;
        self.announce();
        self.redraw_wall();
        self.show_page();
    }

    pub fn coding_places(&self) -> Vec<(i32, RECT)> {
        let (width, high) = (self.px(150), self.px(44));
        let left = self.client().right - self.px(MARGIN) - width;
        vec![
            (
                BACK,
                rect(self.px(18), self.px(14), self.px(92), self.px(40)),
            ),
            (GET, rect(left, self.px(TITLE + 2), width, high)),
        ]
    }

    pub fn install_words(&self) -> String {
        if self.installing.is_some() {
            return "Installing…".into();
        }
        match self.wanted_tools().len() {
            0 => "Install".into(),
            count => format!("Install {count}"),
        }
    }

    pub fn can_install(&self) -> bool {
        self.is_idle() && !self.wanted_tools().is_empty()
    }

    pub fn install_tools(&mut self) {
        let tools = self.wanted_tools();
        if !self.can_install() || !self.confirm(&coding::question(&tools)) {
            return;
        }
        let line = coding::command_line(&tools);
        self.installing = Some((tools, false));
        self.say_coding("The other window shows the progress.", false);
        let window = self.hwnd as isize;
        std::thread::spawn(move || {
            let run = Command::new("cmd.exe")
                .raw_arg(line)
                .creation_flags(CREATE_NEW_CONSOLE)
                .status();
            // What is on this PC then says more than the exit code.
            let run = run.map(drop);
            let run = run.map_err(|error| format!("WinGet could not start: {error}."));
            post(window, News::ToolsDone(run));
        });
    }

    fn say_coding(&mut self, words: &str, bad: bool) {
        self.coding_note = Some((words.into(), bad));
        self.show_page();
    }

    pub fn tools_done(&mut self, result: Result<(), String>) {
        if let Err(error) = result {
            self.installing = None;
            self.say_coding(&error, true);
            return;
        }
        self.linux = Linux::read();
        if let Some((tools, done)) = &mut self.installing {
            *done = true;
            // It was not there before, so nobody else's is taken for ours.
            if tools.iter().any(|tool| tool.id == LINUX) {
                self.linux.make_ours();
            }
        }
        self.say_coding("Looking at what is on this PC now…", false);
        let (window, stop) = (self.hwnd as isize, self.stop.clone());
        std::thread::spawn(move || look_here(window, &stop));
    }

    /// After the list of this PC is read again. An answer from before the end
    /// says nothing yet.
    pub fn tools_found(&mut self, error: Option<&str>) {
        let Some((tools, _)) = self.installing.take_if(|(_, done)| *done) else {
            return;
        };
        if let Some(error) = error {
            return self.say_coding(error, true);
        }
        let count = tools.len();
        let linux = tools.iter().any(|tool| tool.id == LINUX);
        let restart = linux && self.linux.restart && !self.linux.is_here();
        let missing: Vec<&Tool> = tools
            .into_iter()
            .filter(|tool| !self.has_tool(tool.id) && !(restart && tool.id == LINUX))
            .collect();
        if missing.is_empty() {
            let words = if restart {
                "Restart the PC. Then come back here, tick Linux and press Install again."
            } else if linux {
                "Done. Open Ubuntu from Start, and choose a name and a password for it."
            } else {
                "Done. Open a new terminal, so that it finds the new tools."
            };
            self.say_coding(words, false);
        } else {
            let words = if missing.len() > 3 {
                format!("{} of {count} are not on this PC.", missing.len())
            } else {
                format!("Not on this PC: {}.", coding::names(&missing))
            };
            let more = if restart {
                " Linux goes on after a restart."
            } else {
                ""
            };
            self.say_coding(&format!("{words} The other window said why.{more}"), true);
        }
    }

    /// Only the Ubuntu that came from here: another one may hold work that
    /// this app knows nothing about.
    fn remove_linux(&mut self) {
        let question = "Remove Linux?\n\nThis deletes Ubuntu and everything in it: its programs, \
                        and every file and project you keep there. You cannot get them back.";
        if !self.is_idle() || !self.confirm(question) {
            return;
        }
        // The question may have stood there for a while.
        self.linux = Linux::read();
        if !self.linux.is_ours() {
            return self.linux_gone();
        }
        self.work = Some((LINUX.into(), false));
        self.say_coding("Removing Linux…", false);
        let window = self.hwnd as isize;
        std::thread::spawn(move || {
            let run = Command::new("wsl")
                .args(["--unregister", "Ubuntu"])
                .creation_flags(CREATE_NO_WINDOW)
                .status();
            // What is on this PC then says more than the exit code.
            drop(run);
            post(window, News::LinuxGone);
        });
    }

    pub fn linux_gone(&mut self) {
        self.work = None;
        self.ticked.remove(LINUX);
        self.linux = Linux::read();
        if self.linux.is_ours() {
            let words = "Linux is still here. `wsl --unregister Ubuntu` in Terminal says why.";
            self.say_coding(words, true);
        } else {
            self.say_coding("Linux is gone, with everything that was in it.", false);
        }
        self.announce();
        self.redraw_wall();
    }

    pub fn draw_coding_head(&self, paint: &mut Canvas) {
        let theme = self.theme;
        let left = self.px(MARGIN);
        let end = self.coding_places()[1].1.left - self.px(20);
        let line = |top: i32, height: i32| rect(left, self.px(top), end - left, self.px(height));
        let head = self.fonts.get(Font::Long);
        paint.text("Set up coding", line(TITLE, 30), head, theme.text, LEFT);
        let usual = "Tick what you want, then install it all at once.";
        let (words, color) = match &self.coding_note {
            Some((words, true)) => (words.as_str(), theme.danger),
            Some((words, false)) => (words.as_str(), theme.text),
            None => (usual, theme.text_muted),
        };
        paint.text(
            words,
            line(TITLE + 30, 22),
            self.fonts.get(Font::Body),
            color,
            LEFT,
        );
    }

    /// The faces on the large panel: two rows of three.
    pub fn face_places(&self, picture: RECT) -> Vec<(&'static str, RECT)> {
        let (side, gap) = (self.px(CARD_ICON + 32), self.px(14));
        let (width, height) = (3 * side + 2 * gap, 2 * side + gap);
        let left = picture.right - width - self.px(24);
        let top = (picture.top + picture.bottom - height) / 2;
        let place = |index: i32| {
            let (column, row) = (index % 3, index / 3);
            rect(
                left + column * (side + gap),
                top + row * (side + gap),
                side,
                side,
            )
        };
        (0..)
            .zip(coding::FACES)
            .map(|(index, id)| (id, place(index)))
            .collect()
    }

    /// The tick box of a card.
    pub fn draw_tick(&self, paint: &mut Canvas, card: RECT, on: bool) {
        let theme = self.theme;
        let side = self.px(22);
        let left = card.right - self.px(39);
        let area = rect(left, (card.top + card.bottom - side) / 2, side, side);
        let (fill, line) = if on {
            (theme.accent_fill, theme.accent_fill)
        } else {
            (theme.background, theme.text_muted)
        };
        paint.boxed(area, self.px(7), self.px(1), fill, line);
        if on {
            let center = (left + side / 2, (area.top + area.bottom) / 2);
            self.draw_mark(paint, (center.0 as f32, center.1 as f32), theme.accent_text);
        }
    }

    /// What a screen reader hears after the name.
    pub fn tick_words(&self, id: &str) -> &'static str {
        match (self.has_tool(id), self.is_ticked(id)) {
            (true, _) => "on this PC",
            (_, true) => "ticked",
            _ => "not ticked",
        }
    }

    /// Hides or shows what the head of the window has otherwise.
    pub fn put_top(&self, hwnd: HWND, area: RECT) {
        put(hwnd, area, self.page.is_none() && !self.coding);
    }
}
