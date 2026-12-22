use crate::app::{file_name, limits, start_question, AppController, PROTECTIONS};
use crate::policy::ProfileKind;
use crate::windows::{check, unprotected_drives, JobLauncher};
use crate::SystemClock;
use design_tokens::ui::win32::panel::{self, End, Event, Item, Mark, Panel, Spec, View};
use design_tokens::ui::win32::IconKind;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::Duration;
use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows_sys::Win32::UI::Shell::IsUserAnAdmin;

const START: usize = 0;
const PROGRAM: usize = 1;
const FOLDER: usize = 2;
const LOG: usize = 3;
const STOP: usize = 4;
const ADMIN: usize = 5;

static SPEC: Spec = Spec {
    class: "LyfeOS.Sandbox.Window",
    title: "Sandbox",
    icon: IconKind::Sandbox,
    size: (600, 640),
    intro: "Runs a program with limits. It is not a full sandbox yet.",
    fields: &[],
    list: "Programs and protection",
    buttons: &["Start", "Program", "Folder", "Log", "Stop all", "Admin off"],
    single: true,
};

struct Window {
    controller: AppController<JobLauncher, SystemClock>,
    kind: ProfileKind,
    program: String,
    folder: String,
    /// Keep programs out of every file but those in the folder.
    protect: bool,
    /// Whether the protection passed its test on this PC, once it was tested.
    tested: Option<bool>,
    show_log: bool,
    /// Looks for programs that ended, for as long as it is kept.
    ticker: Option<Sender<()>>,
}

pub fn run() -> Result<(), String> {
    let local = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    let log = PathBuf::from(local)
        .join("LyfeOS")
        .join("Sandbox")
        .join("audit.jsonl");
    let window = Window {
        controller: AppController::new(JobLauncher::new(), SystemClock, log)?,
        kind: ProfileKind::Standard,
        program: String::new(),
        folder: String::new(),
        protect: true,
        tested: None,
        show_log: false,
        ticker: None,
    };
    panel::run(&SPEC, Box::new(window))
}

impl Panel for Window {
    fn event(&mut self, view: &View, event: Event) {
        match event {
            Event::Start => {
                view.set_empty("Nothing yet", "Programs you start show up here.", false);
                self.refresh(view);
                if let Some(path) = &self.controller.damaged_log {
                    view.say(&format!(
                        "The old log was damaged, so a new one was started. The old one is kept as {}.",
                        path.display()
                    ));
                }
            }
            Event::Button(START) => self.start(view),
            Event::Button(PROGRAM) => self.choose_program(view),
            Event::Button(FOLDER) => self.choose_folder(view),
            Event::Button(LOG) => {
                self.show_log = !self.show_log;
                view.say(if self.show_log {
                    "The last 100 things that happened in Sandbox."
                } else {
                    ""
                });
                self.refresh(view);
            }
            Event::Button(STOP) => self.stop(view),
            Event::Button(ADMIN) => {
                let admin = &mut self.controller.launcher_mut().admin;
                *admin = !*admin;
                view.say(if *admin {
                    "Admin on. Windows asks you first when a folder needs it. Programs in Sandbox never get admin rights."
                } else {
                    "Admin off. Sandbox works without it, except in folders that only an administrator can change."
                });
                self.refresh(view);
            }
            Event::Open(row) if !self.show_log => {
                match row.checked_sub(self.controller.running().len()) {
                    Some(0) => self.choose_program(view),
                    Some(1) => self.choose_folder(view),
                    Some(2) => {
                        self.protect = !self.protect;
                        self.refresh(view);
                        view.select(row);
                    }
                    Some(3) => {
                        self.kind = match self.kind {
                            ProfileKind::Standard => ProfileKind::Strict,
                            ProfileKind::Strict => ProfileKind::Standard,
                        };
                        self.refresh(view);
                        view.select(row);
                    }
                    _ => {}
                }
            }
            Event::Files(files) => {
                for path in files {
                    self.chosen(&path);
                }
                self.refresh(view);
            }
            Event::Wake => {
                let ended = self.controller.clear_ended();
                if !ended.is_empty() {
                    self.refresh(view);
                    // Store apps and some launchers hand over to another process.
                    view.say(&format!(
                        "{} ended. If its window is still open, it runs outside Sandbox, without limits.",
                        ended.join(", ")
                    ));
                }
            }
            _ => {}
        }
    }

    fn closing(&mut self, view: &View) -> bool {
        let close = !self.controller.has_sessions()
            || view.confirm("Close Sandbox?\n\nThis also ends the programs that run in it. Save your work in them first.");
        if close {
            self.controller.stop_all("Sandbox was closed");
        }
        close
    }
}

impl Window {
    fn refresh(&mut self, view: &View) {
        let running = self.controller.running();
        if running.is_empty() {
            self.ticker = None;
        }
        view.headline(&match (self.show_log, running.len()) {
            (true, _) => "Log".into(),
            (_, 0) => "Nothing is running".into(),
            (_, 1) => "1 program is running".into(),
            (_, count) => format!("{count} programs are running"),
        });
        for button in [START, PROGRAM, FOLDER] {
            view.show_button(button, !self.show_log);
        }
        view.set_button(LOG, if self.show_log { "Back" } else { "Log" });
        view.show_button(STOP, !running.is_empty());
        let admin = self.controller.launcher_mut().admin;
        view.set_lamp(ADMIN, admin, if admin { "Admin on" } else { "Admin off" });
        let ready = !self.program.is_empty() && !self.folder.is_empty();
        view.enable(START, ready);
        view.set_primary(match (self.program.is_empty(), self.folder.is_empty()) {
            (true, _) => PROGRAM,
            (_, true) => FOLDER,
            _ => START,
        });
        if self.show_log {
            view.set_items(match self.controller.log() {
                Ok(lines) => lines
                    .into_iter()
                    .map(|line| {
                        item(
                            line.text,
                            line.detail,
                            None,
                            End::Text(local_time(line.time_ms)),
                        )
                    })
                    .collect(),
                Err(error) => vec![item("The log cannot be read", error, None, text(""))],
            });
            return;
        }
        let mut items = Vec::new();
        for one in running {
            let kind = match one.kind {
                ProfileKind::Standard => "Standard",
                ProfileKind::Strict => "Strict",
            };
            let (words, color) = match one.error {
                Some(_) => ("Cannot be checked", "sakura"),
                None => ("Running", "mint"),
            };
            items.push(item(
                one.program,
                format!(
                    "{kind}, files {}, in {}",
                    if one.protected {
                        "protected"
                    } else {
                        "not protected"
                    },
                    one.folder
                ),
                Some(("mint", Mark::Text("RUN".into()))),
                End::Chip(words.into(), color),
            ));
        }
        items.push(choice(
            &self.program,
            "Program",
            "Choose one, or drop it here",
        ));
        items.push(choice(&self.folder, "Folder", "Where the program starts"));
        items.push(item(
            "Protect my files",
            match (self.protect, self.tested) {
                (false, _) => "Off: it can open, change and delete all your files".into(),
                (true, None) => "Start tests this first, and stops if it does not work".into(),
                (true, Some(false)) => "It does not work on this PC. Nothing will start".into(),
                (true, Some(true)) => {
                    let drives = unprotected_drives();
                    if drives.is_empty() {
                        "Tested on this PC: it can only use its folder".into()
                    } else {
                        format!("Tested, but not possible for drive {}", drives.join(", "))
                    }
                }
            },
            // Green only once it is proven here.
            Some(match (self.protect, self.tested) {
                (true, Some(true)) => ("mint", Mark::Check),
                (true, None) => ("sky", Mark::Text("?".into())),
                _ => ("sakura", Mark::Text("!".into())),
            }),
            End::Switch(self.protect),
        ));
        let strict = self.kind == ProfileKind::Strict;
        items.push(item(
            "Strict",
            if strict {
                format!("Only tighter limits: {}", limits(self.kind))
            } else {
                format!("Off. Limits now: {}", limits(self.kind))
            },
            Some(("lilac", Mark::Text("MAX".into()))),
            End::Switch(strict),
        ));
        items.extend(PROTECTIONS.iter().map(|one| {
            let (color, mark, words) = if one.on {
                ("mint", Mark::Check, "Protected")
            } else {
                ("sakura", Mark::Text("!".into()), "Not protected")
            };
            let end = End::Chip(words.into(), color);
            item(one.title, one.detail, Some((color, mark)), end)
        }));
        view.set_items(items);
    }

    fn choose_program(&mut self, view: &View) {
        let filter = [("Programs", "*.exe")];
        if let Some(path) = view.open_files("Choose a program", &filter, false).pop() {
            self.chosen(&path);
            self.refresh(view);
        }
    }

    fn choose_folder(&mut self, view: &View) {
        if let Some(path) = view.choose_folder("Choose the folder the program starts in") {
            self.chosen(&path);
            self.refresh(view);
        }
    }

    fn chosen(&mut self, path: &Path) {
        let text = path.to_string_lossy().into_owned();
        if path.is_dir() {
            self.folder = text;
        } else if path
            .extension()
            .is_some_and(|end| end.eq_ignore_ascii_case("exe"))
        {
            self.program = text;
        }
    }

    fn start(&mut self, view: &View) {
        if unsafe { IsUserAnAdmin() } != 0 {
            view.say("Sandbox was opened as administrator, and programs in it would be too. Close it and open it the normal way.");
            return;
        }
        let folder = self.protect.then_some(self.folder.as_str());
        if !view.confirm(&start_question(self.kind, &self.program, folder)) {
            return;
        }
        if self.protect && self.tested != Some(true) {
            view.say("Testing the file protection on this PC");
            let tested = std::env::current_exe()
                .map_err(|error| error.to_string())
                .and_then(|own| check::run(&own, true));
            self.tested = Some(tested.is_ok());
            if let Err(error) = tested {
                self.refresh(view);
                view.say(&format!(
                    "Nothing was started: the file protection failed its test on this PC ({error})."
                ));
                return;
            }
        }
        let started = self
            .controller
            .start(&self.folder, &self.program, self.kind, self.protect);
        self.refresh(view);
        match started {
            Ok(_) => {
                view.say("");
                self.ticker.get_or_insert_with(|| {
                    let (sender, stop) = channel();
                    let waker = view.waker();
                    std::thread::spawn(move || {
                        let pause = Duration::from_secs(2);
                        while stop.recv_timeout(pause) == Err(RecvTimeoutError::Timeout) {
                            waker.wake();
                        }
                    });
                    sender
                });
            }
            Err(error) => view.say(&error),
        }
    }

    fn stop(&mut self, view: &View) {
        let errors = self.controller.stop_all("You pressed Stop all");
        self.refresh(view);
        view.say(&if errors.is_empty() {
            "Everything in Sandbox is stopped.".into()
        } else {
            format!("Stopping reported a problem: {}", errors.join("; "))
        });
    }
}

fn text(words: &str) -> End {
    End::Text(words.into())
}

fn item(
    title: impl Into<String>,
    detail: impl Into<String>,
    badge: Option<(&'static str, Mark)>,
    end: End,
) -> Item {
    Item {
        title: title.into(),
        detail: detail.into(),
        badge,
        end,
    }
}

/// A row for the program or the folder: what was chosen, or what to do.
fn choice(path: &str, what: &str, hint: &str) -> Item {
    let mark = if what == "Folder" {
        Mark::Folder
    } else {
        Mark::Text("EXE".into())
    };
    if path.is_empty() {
        item(what, hint, Some(("sky", Mark::Plus)), text("Not chosen"))
    } else {
        item(file_name(path), path, Some(("sky", mark)), text(what))
    }
}

/// The date and time on this PC's clock.
fn local_time(unix_ms: u64) -> String {
    // Windows counts 100 ns steps from 1601.
    let steps = (unix_ms + 11_644_473_600_000) * 10_000;
    let file = FILETIME {
        dwLowDateTime: steps as u32,
        dwHighDateTime: (steps >> 32) as u32,
    };
    let (mut utc, mut local) = unsafe { std::mem::zeroed::<(SYSTEMTIME, SYSTEMTIME)>() };
    let known = unsafe {
        FileTimeToSystemTime(&file, &mut utc) != 0
            && SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) != 0
    };
    if !known {
        return String::new();
    }
    format!(
        "{:02}/{:02} {:02}:{:02}",
        local.wDay, local.wMonth, local.wHour, local.wMinute
    )
}
