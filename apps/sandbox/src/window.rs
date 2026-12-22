use crate::app::{start_question, AppController, PROTECTION_SUMMARY};
use crate::policy::ProfileKind;
use crate::windows::JobLauncher;
use crate::SystemClock;
use design_tokens::ui::win32::panel::{self, Event, Field, Panel, Spec, View};
use design_tokens::ui::win32::IconKind;
use std::path::PathBuf;

const START: usize = 0;
const FOLDER: usize = 1;
const PROGRAM: usize = 2;
const MODE: usize = 3;
const REFRESH: usize = 4;
const STOP: usize = 5;
const READY_STATUS: &str = "Same user · files and network unchanged · Strict adds budgets only";
const STANDARD_STATUS: &str = "Standard · 50% CPU · 4 GiB · no file/network/input isolation";
const STRICT_STATUS: &str = "Strict · 25% CPU · 2 GiB · tighter budgets only, no extra isolation";

static SPEC: Spec = Spec {
    class: "LyfeOS.Sandbox.Window",
    title: "Sandbox",
    icon: IconKind::LyfeOs,
    size: (900, 600),
    intro: PROTECTION_SUMMARY,
    fields: &[
        Field {
            label: "Folder",
            secret: false,
        },
        Field {
            label: "Program",
            secret: false,
        },
    ],
    list: "Protection, sessions & activity",
    buttons: &[
        "Start",
        "Pick folder",
        "Pick program",
        "Mode: Standard",
        "Refresh",
        "Stop everything",
    ],
    single: true,
};

struct Window {
    controller: AppController<JobLauncher, SystemClock>,
    kind: ProfileKind,
    folder: String,
    program: String,
}

impl Window {
    fn new() -> Result<Self, String> {
        let local = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
        let audit = PathBuf::from(local)
            .join("LyfeOS")
            .join("Sandbox")
            .join("audit.jsonl");
        Ok(Self {
            controller: AppController::new(JobLauncher::new(), SystemClock, audit)?,
            kind: ProfileKind::Standard,
            folder: String::new(),
            program: String::new(),
        })
    }

    fn sync_fields(&mut self, view: &View) {
        self.folder = view.field(0);
        self.program = view.field(1);
    }

    fn refresh(&mut self, view: &View) {
        let select_session = self.controller.has_sessions();
        let rows = self.controller.rows();
        view.set_rows(
            rows.iter()
                .map(|(label, value)| (label.as_str(), value.as_str())),
        );
        if select_session {
            view.select(4);
        }
        self.buttons(view);
    }

    fn buttons(&self, view: &View) {
        view.enable(
            START,
            !self.folder.trim().is_empty() && !self.program.trim().is_empty(),
        );
        view.enable(STOP, self.controller.has_sessions());
        view.set_button(
            MODE,
            match self.kind {
                ProfileKind::Standard => "Mode: Standard",
                ProfileKind::Strict => "Mode: Strict",
            },
        );
    }

    fn start(&mut self, view: &View) {
        self.sync_fields(view);
        self.buttons(view);
        if self.folder.trim().is_empty() || self.program.trim().is_empty() {
            view.say("Choose both a folder and a program.");
            return;
        }
        if !view.confirm(&start_question(self.kind)) {
            view.say("Not started. No program was launched.");
            return;
        }
        match self
            .controller
            .start(&self.folder, &self.program, self.kind)
        {
            Ok(id) => {
                self.refresh(view);
                view.say(&format!("{id} running · Job limits only"));
            }
            Err(error) => {
                self.refresh(view);
                view.say(&error);
            }
        }
    }

    fn stop(&mut self, view: &View) {
        let errors = self.controller.stop_all("Stop everything button");
        self.refresh(view);
        if errors.is_empty() {
            view.say("Stop requested · outside-job processes are not swept");
        } else {
            view.say(&format!("Stop reported errors: {}", errors.join(" | ")));
        }
    }
}

impl Panel for Window {
    fn event(&mut self, view: &View, event: Event) {
        match event {
            Event::Start => {
                self.refresh(view);
                view.say(READY_STATUS);
            }
            Event::Typed(_) => {
                self.sync_fields(view);
                self.buttons(view);
            }
            Event::Button(FOLDER) => {
                if let Some(folder) = view.choose_folder("Choose the working folder") {
                    view.set_field(0, &folder.to_string_lossy());
                    self.sync_fields(view);
                    self.buttons(view);
                }
            }
            Event::Button(PROGRAM) => {
                if let Some(program) = view
                    .open_files(
                        "Choose a program",
                        &[("Programs", "*.exe"), ("All files", "*.*")],
                        false,
                    )
                    .pop()
                {
                    view.set_field(1, &program.to_string_lossy());
                    self.sync_fields(view);
                    self.buttons(view);
                }
            }
            Event::Button(MODE) => {
                self.kind = match self.kind {
                    ProfileKind::Standard => ProfileKind::Strict,
                    ProfileKind::Strict => ProfileKind::Standard,
                };
                self.buttons(view);
                view.say(match self.kind {
                    ProfileKind::Standard => STANDARD_STATUS,
                    ProfileKind::Strict => STRICT_STATUS,
                });
            }
            Event::Button(START) | Event::Submit(_) => self.start(view),
            Event::Button(REFRESH) => {
                self.refresh(view);
                let count = self.controller.running().len();
                view.say(&format!("{count} session(s) · PIDs refreshed"));
            }
            Event::Button(STOP) => self.stop(view),
            Event::Files(files) => {
                if let [path] = &files[..] {
                    if path.is_dir() {
                        view.set_field(0, &path.to_string_lossy());
                    } else if path.is_file() {
                        view.set_field(1, &path.to_string_lossy());
                    }
                    self.sync_fields(view);
                    self.buttons(view);
                }
            }
            _ => {}
        }
    }

    fn closing(&mut self, _view: &View) -> bool {
        let _ = self.controller.stop_all("window closed");
        true
    }
}

pub fn run() -> Result<(), String> {
    panel::run(&SPEC, Box::new(Window::new()?))
}
