use crate::{import_args, read_this_pc, read_updates, update_all_args, PcFile, State, Update};
use design_tokens::ui::win32::panel::{self, End, Event, Item, Mark, Panel, Spec, View};
use design_tokens::ui::win32::IconKind;
use packages::{CancellationToken, SystemCommandRunner};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{channel, Receiver};

static SPEC: Spec = Spec {
    class: "LyfeOS.Packages.Window",
    title: "Packages",
    icon: IconKind::Packages,
    size: (600, 680),
    intro: "Update your apps, or save the list and get them back on a fresh Windows.",
    fields: &[],
    list: "Apps",
    buttons: &[
        "Save this PC",
        "Open a saved file",
        "Install missing",
        "Update all",
    ],
    single: true,
};
const SAVE: usize = 0;
const OPEN: usize = 1;
const INSTALL: usize = 2;
const UPDATE: usize = 3;
const FILTER: &[(&str, &str)] = &[("My PC file", "*.json")];
const CREATE_NEW_CONSOLE: u32 = 0x10;

type Answer = Result<(PcFile, bool, Result<Vec<Update>, String>), String>;

enum Work {
    Reading,
    Installing,
    Updating,
}

/// What WinGet does in its own window before the list is read again.
enum Job {
    Import(PathBuf),
    Update,
}

struct Window {
    list: Option<PathBuf>,
    this_pc: Option<PcFile>,
    opened: Option<PcFile>,
    updates: Vec<Update>,
    work: Option<(Work, Receiver<Answer>)>,
    stop: CancellationToken,
}

/// Writes the list to this file, without a window.
pub fn save(file: &Path) -> Result<(), String> {
    let stop = CancellationToken::new();
    let (this_pc, _) = read_this_pc(&mut SystemCommandRunner, &temp("this-pc"), &stop)?;
    std::fs::write(file, this_pc.text()).map_err(|error| error.to_string())
}

/// `list` is a saved file to open at once.
pub fn run(list: Option<PathBuf>) -> Result<(), String> {
    let window = Window {
        list,
        this_pc: None,
        opened: None,
        updates: Vec::new(),
        work: None,
        stop: CancellationToken::new(),
    };
    panel::run(&SPEC, Box::new(window))
}

fn temp(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("lyfeos-{name}-{}.json", std::process::id()))
}

impl Panel for Window {
    fn event(&mut self, view: &View, event: Event) {
        match event {
            Event::Start => {
                let hint = "WinGet is making the list. This can take a minute.";
                view.set_empty("Looking at your apps", hint, false);
                self.start(view, None);
                if let Some(list) = self.list.take() {
                    self.open(view, list);
                }
            }
            Event::Wake => self.finished(view),
            Event::Button(SAVE) => self.save(view),
            Event::Button(OPEN) => {
                if let Some(path) = view.open_files("Open a my PC file", FILTER, false).pop() {
                    self.open(view, path);
                }
            }
            Event::Files(paths) => {
                if let Some(path) = paths.into_iter().next() {
                    self.open(view, path);
                }
            }
            Event::Button(INSTALL) => self.install(view),
            Event::Button(UPDATE) => self.update(view),
            _ => {}
        }
    }

    fn closing(&mut self, _view: &View) -> bool {
        // Stops reading. An installation goes on in WinGet's own window.
        self.stop.cancel();
        true
    }
}

impl Window {
    /// Reads this PC, after WinGet did the job.
    fn start(&mut self, view: &View, job: Option<Job>) {
        let (sender, messages) = channel();
        let (waker, stop) = (view.waker(), self.stop.clone());
        let work = match job {
            Some(Job::Import(_)) => Work::Installing,
            Some(Job::Update) => Work::Updating,
            None => Work::Reading,
        };
        view.say(match work {
            Work::Installing => "Installing in the WinGet window",
            Work::Updating => "Updating in the WinGet window",
            Work::Reading => "Asking WinGet which apps are on this PC",
        });
        std::thread::spawn(move || {
            let result = (|| {
                if let Some(job) = job {
                    let args = match &job {
                        Job::Import(file) => import_args(file),
                        Job::Update => update_all_args(),
                    };
                    let done = Command::new("winget")
                        .args(args)
                        .creation_flags(CREATE_NEW_CONSOLE)
                        .status();
                    if let Job::Import(file) = &job {
                        let _ = std::fs::remove_file(file);
                    }
                    // Which apps are there now says more than the exit code.
                    done.map_err(|error| format!("WinGet could not start: {error}"))?;
                }
                let runner = &mut SystemCommandRunner;
                let (file, without_store) = read_this_pc(runner, &temp("this-pc"), &stop)?;
                Ok((file, without_store, read_updates(runner, &stop)))
            })();
            if sender.send(result).is_ok() {
                waker.wake();
            }
        });
        self.work = Some((work, messages));
        self.show(view);
    }

    fn finished(&mut self, view: &View) {
        let Some((work, messages)) = &self.work else {
            return;
        };
        let Ok(result) = messages.try_recv() else {
            return;
        };
        let installed = matches!(work, Work::Installing);
        let updated = matches!(work, Work::Updating);
        self.work = None;
        match result {
            Err(error) => {
                view.set_empty("No list yet", "Fix that, then open Packages again.", false);
                self.show(view);
                view.say(&error);
            }
            Ok((file, without_store, updates)) => {
                self.this_pc = Some(file);
                let failed = updates.as_ref().err().cloned();
                self.updates = updates.unwrap_or_default();
                self.show(view);
                if let Some(error) = failed {
                    view.say(&error);
                } else if updated && !self.updates.is_empty() {
                    view.say("These did not update. WinGet's window said why.");
                } else if updated {
                    view.say("Every app that WinGet knows is up to date.");
                } else if without_store {
                    view.say("Store apps are listed as by hand. Run `winget list` once to accept the Store's terms.");
                } else if installed && self.missing() == 0 {
                    view.say("Every app WinGet can install is on this PC.");
                }
            }
        }
    }

    fn missing(&self) -> usize {
        match (&self.opened, &self.this_pc) {
            (Some(opened), Some(this_pc)) => {
                let rows = opened.compare(this_pc);
                rows.iter().filter(|row| row.1 == State::Missing).count()
            }
            _ => 0,
        }
    }

    fn show(&self, view: &View) {
        let idle = self.work.is_none();
        view.enable(SAVE, idle && self.this_pc.is_some());
        view.enable(OPEN, idle);
        view.enable(INSTALL, idle && self.missing() > 0);
        view.show_button(INSTALL, self.opened.is_some());
        let update = self.opened.is_none() && !self.updates.is_empty();
        view.show_button(UPDATE, update);
        view.enable(UPDATE, idle && update);
        view.set_primary(match (&self.opened, update) {
            (Some(_), _) => INSTALL,
            (None, true) => UPDATE,
            (None, false) => SAVE,
        });
        let Some(this_pc) = &self.this_pc else {
            return;
        };
        if let Some(opened) = &self.opened {
            let rows = opened.compare(this_pc);
            view.set_items(rows.iter().map(|(name, state)| item(name, *state)));
            let count = |state| rows.iter().filter(|row| row.1 == state).count();
            view.headline(&match count(State::Missing) {
                0 => "Nothing left to install".into(),
                1 => "1 app to get back".into(),
                missing => format!("{missing} apps to get back"),
            });
            if idle {
                view.say(&format!(
                    "{} to reinstall by hand, {} already on this PC",
                    count(State::ByHand),
                    count(State::OnThisPc)
                ));
            }
            return;
        }
        let (ids, by_hand) = (this_pc.ids(), this_pc.by_hand());
        let has_update = |id: &str| self.updates.iter().any(|one| one.id == id);
        let updates = self.updates.iter().map(|one| Item {
            title: one.name.clone(),
            detail: format!("{} → {}", one.from, one.to),
            badge: Some(("sky", Mark::Text("New".into()))),
            end: End::Text("Update".into()),
        });
        let again = ids.iter().filter(|id| !has_update(id));
        let again = again.map(|id| item(id, State::OnThisPc));
        let hand = by_hand.iter().map(|name| item(name, State::ByHand));
        view.set_items(updates.chain(again).chain(hand));
        let count = format!("{} apps on this PC", ids.len() + by_hand.len());
        view.headline(&match self.updates.len() {
            0 => count,
            1 => format!("{count}, 1 update"),
            updates => format!("{count}, {updates} updates"),
        });
        if idle {
            view.say(&format!(
                "WinGet can put {} back on a fresh Windows. {} you reinstall by hand.",
                ids.len(),
                by_hand.len()
            ));
        }
    }

    fn save(&self, view: &View) {
        let Some(this_pc) = self.this_pc.as_ref().filter(|_| self.work.is_none()) else {
            return;
        };
        let title = "Save my PC file";
        if let Some(path) = view.save_file(title, FILTER, "My PC.json") {
            view.say(&match std::fs::write(&path, this_pc.text()) {
                Ok(()) => "Saved. Keep it somewhere that is not on this PC.".to_string(),
                Err(error) => format!("Could not save: {error}"),
            });
        }
    }

    fn open(&mut self, view: &View, path: PathBuf) {
        let file = std::fs::read_to_string(&path)
            .map_err(|error| format!("Could not open the file: {error}"))
            .and_then(|text| PcFile::parse(&text));
        match file {
            Ok(file) => {
                self.opened = Some(file);
                self.show(view);
                if self.this_pc.is_none() && self.work.is_none() {
                    // WinGet failed at the start; it may be installed by now.
                    self.start(view, None);
                }
            }
            Err(error) => view.say(&error),
        }
    }

    fn update(&mut self, view: &View) {
        let question = format!(
            "Update {} with WinGet?\n\nSave your work first: an app that is open may close. WinGet opens its own window with the progress. Windows asks before an installer changes the whole PC.\n\nTo keep an app as it is, type winget pin add and its name in Terminal first.",
            match self.updates.len() {
                1 => "1 app".into(),
                count => format!("{count} apps"),
            }
        );
        if self.work.is_none() && !self.updates.is_empty() && view.confirm(&question) {
            self.start(view, Some(Job::Update));
        }
    }

    fn install(&mut self, view: &View) {
        let (Some(opened), Some(this_pc)) = (&self.opened, &self.this_pc) else {
            return;
        };
        let question = format!(
            "Install the missing apps with WinGet? ({})\n\nWinGet opens its own window. It shows the progress and asks about licence terms there. Windows asks before an installer changes the whole PC.\n\nTo skip an app, delete it from the file first.",
            self.missing()
        );
        if self.work.is_some() || !view.confirm(&question) {
            return;
        }
        let file = temp("install");
        let list = format!("{:#}\n", opened.missing(this_pc));
        match std::fs::write(&file, list) {
            Ok(()) => self.start(view, Some(Job::Import(file))),
            Err(error) => view.say(&format!("Could not start: {error}")),
        }
    }
}

/// `Mozilla.Firefox` is Firefox, by Mozilla. Names that are not such an id,
/// like `Paint 3.5` or a Store code, stay whole.
fn item(name: &str, state: State) -> Item {
    let id = name.split_once('.').filter(|(maker, app)| {
        !name.contains(' ') && !maker.is_empty() && app.starts_with(char::is_alphabetic)
    });
    let (detail, title) = id.unwrap_or(("", name));
    let (color, mark) = match state {
        State::OnThisPc => ("mint", Mark::Check),
        State::Missing => ("sky", Mark::Plus),
        State::ByHand => ("butter", Mark::Text("!".into())),
    };
    Item {
        title: title.replace('.', " "),
        detail: detail.into(),
        badge: Some((color, mark)),
        end: End::Text(state.label().into()),
    }
}
