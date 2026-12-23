use crate::{import_args, read_this_pc, PcFile, State};
use design_tokens::ui::win32::panel::{self, End, Event, Item, Mark, Panel, Spec, View};
use design_tokens::ui::win32::IconKind;
use packages::{CancellationToken, SystemCommandRunner};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{channel, Receiver};

static SPEC: Spec = Spec {
    class: "LyfeOS.Packages.Window",
    title: "Packages",
    icon: IconKind::Packages,
    size: (600, 680),
    intro: "Save the list of your apps, then get them back on a fresh Windows.",
    fields: &[],
    list: "Apps",
    buttons: &["Save this PC", "Open a saved file", "Install missing"],
    single: true,
};
const SAVE: usize = 0;
const OPEN: usize = 1;
const INSTALL: usize = 2;
const FILTER: &[(&str, &str)] = &[("My PC file", "*.json")];
const CREATE_NEW_CONSOLE: u32 = 0x10;

type Answer = Result<(PcFile, bool), String>;

enum Work {
    Reading,
    Installing,
}

struct Window {
    this_pc: Option<PcFile>,
    opened: Option<PcFile>,
    work: Option<(Work, Receiver<Answer>)>,
    stop: CancellationToken,
}

pub fn run() -> Result<(), String> {
    let window = Window {
        this_pc: None,
        opened: None,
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
    /// Reads this PC, after installing what `import` names.
    fn start(&mut self, view: &View, import: Option<PathBuf>) {
        let (sender, messages) = channel();
        let (waker, stop) = (view.waker(), self.stop.clone());
        let work = match import {
            Some(_) => Work::Installing,
            None => Work::Reading,
        };
        view.say(match work {
            Work::Installing => "Installing in the WinGet window",
            Work::Reading => "Asking WinGet which apps are on this PC",
        });
        std::thread::spawn(move || {
            let result = (|| {
                if let Some(file) = import {
                    let installed = Command::new("winget")
                        .args(import_args(&file))
                        .creation_flags(CREATE_NEW_CONSOLE)
                        .status();
                    let _ = std::fs::remove_file(&file);
                    // Which apps are there now says more than the exit code.
                    installed.map_err(|error| format!("WinGet could not start: {error}"))?;
                }
                read_this_pc(&mut SystemCommandRunner, &temp("this-pc"), &stop)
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
        self.work = None;
        match result {
            Err(error) => {
                view.set_empty("No list yet", "Fix that, then open Packages again.", false);
                self.show(view);
                view.say(&error);
            }
            Ok((file, without_store)) => {
                self.this_pc = Some(file);
                self.show(view);
                if without_store {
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
        view.set_primary(if self.opened.is_some() { INSTALL } else { SAVE });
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
        let again = ids.iter().map(|id| item(id, State::OnThisPc));
        let hand = by_hand.iter().map(|name| item(name, State::ByHand));
        view.set_items(again.chain(hand));
        view.headline(&format!("{} apps on this PC", ids.len() + by_hand.len()));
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
            Ok(()) => self.start(view, Some(file)),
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
