use crate::{headline, is_pack, names, newest_pack, note, sort, summary, versions, Done};
use design_tokens::ui::win32::panel::{self, End, Event, Item, Mark, Panel, Spec, View};
use design_tokens::ui::win32::IconKind;
use setup::{
    change_over, lock, ChangeOver, Paths, Running, Setup, SetupError, SystemHost, UpdateRow,
    UpdaterReleases,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

static SPEC: Spec = Spec {
    class: "LyfeOS.Updates.Window",
    title: "Updates",
    icon: IconKind::Updates,
    size: (640, 680),
    intro: "This updates LyfeOS apps. Windows Update is separate.",
    fields: &[],
    list: "Your LyfeOS apps",
    buttons: &["Update all", "Update this app", "Go back", "Choose a pack"],
    single: true,
};
const ALL: usize = 0;
const ONE: usize = 1;
const BACK: usize = 2;
const PACK: usize = 3;
/// Where scripts/build-pack.ps1 puts packs.
const BUILD_FOLDER: &str = "D:\\LyfeOS\\build";

enum Job {
    Check,
    /// Id and name of each app, and whether open ones close and open again.
    Update(Vec<(String, String)>, bool),
    GoBack(String, String),
}

enum Message {
    Step(String),
    Done(Outcome),
}

/// The apps as they are after a job, and how the job went.
#[derive(Default)]
struct Outcome {
    rows: Vec<UpdateRow>,
    said: String,
    /// Id and reason of each app that did not update.
    failed: Vec<(String, String)>,
    /// The apps could not be read, or the pack was refused.
    problem: Option<(&'static str, String)>,
}

struct Window {
    rows: Vec<UpdateRow>,
    pack: Option<PathBuf>,
    work: Option<Receiver<Message>>,
    /// Set when the window should close: the app being updated is finished,
    /// the others are left as they are.
    stop: Arc<AtomicBool>,
}

pub fn run() -> Result<(), String> {
    let mut folders = vec![PathBuf::from(BUILD_FOLDER)];
    if let Some(home) = std::env::var_os("USERPROFILE") {
        folders.push(PathBuf::from(home).join("Downloads"));
    }
    let window = Window {
        rows: Vec::new(),
        pack: newest_pack(&folders),
        work: None,
        stop: Arc::default(),
    };
    panel::run(&SPEC, Box::new(window))
}

/// Does the job, then reads every app again, so the list shows what is true.
fn work(job: Job, pack: Option<PathBuf>, stop: &AtomicBool, step: &dyn Fn(String)) -> Outcome {
    let mut out = Outcome::default();
    if let Err(error) = try_work(job, pack, stop, step, &mut out) {
        out.problem = Some(("Could not check for updates", error));
    }
    sort(&mut out.rows);
    out
}

fn try_work(
    job: Job,
    pack: Option<PathBuf>,
    stop: &AtomicBool,
    step: &dyn Fn(String),
    out: &mut Outcome,
) -> Result<(), String> {
    let _lock = lock()?;
    let paths = paths()?;
    let root = paths.root.clone();
    let open_again = |name: &str| step(format!("Closing {name}. It may ask you something"));
    let mut setup = Setup::new(SystemHost, UpdaterReleases::built_in()?, paths);
    // An older version of this window left `launch.json` as it was.
    if let Err(error) = setup.relink_all() {
        out.problem = Some(("An app may not start", error.to_string()));
    }
    match job {
        Job::Check => {}
        Job::Update(apps, reopen) => {
            let pack = pack.as_deref().ok_or("Choose a pack first.")?;
            let mut done = Done::default();
            for (index, (id, name)) in apps.iter().enumerate() {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                if session_core::game_runs() {
                    done.waiting = apps.len() - index;
                    break;
                }
                step(format!("Updating {name}, {} of {}", index + 1, apps.len()));
                if let Err(error) = setup.update_app(id, pack) {
                    out.failed.push((id.clone(), error.to_string()));
                    continue;
                }
                done.updated += 1;
                // The new version is in place already, so whatever happens to
                // this window now, the app opens.
                match change(&root, id, reopen, || open_again(name)) {
                    ChangeOver::NotOpen | ChangeOver::OpenAgain => {}
                    ChangeOver::StillOpen => done.open.push(name.clone()),
                    ChangeOver::Closed => done.closed.push(name.clone()),
                }
            }
            done.failed = out.failed.len();
            out.said = summary(&done);
        }
        Job::GoBack(..) if session_core::game_runs() => {
            out.said = summary(&Done {
                waiting: 1,
                ..Done::default()
            });
        }
        Job::GoBack(id, name) => {
            step(format!("Going back with {name}"));
            out.said = match setup.go_back(&id) {
                Ok(version) => {
                    match change(&root, &id, true, || open_again(&name)) {
                        ChangeOver::NotOpen | ChangeOver::OpenAgain => {
                            format!("{name} is back on {version}.")
                        }
                        ChangeOver::StillOpen => {
                            format!("{name} is back on {version}. Exit it, or sign out, to change to that.")
                        }
                        ChangeOver::Closed => {
                            format!("{name} is back on {version}. Please open it yourself.")
                        }
                    }
                }
                Err(error) => format!("{name} did not change: {error}"),
            };
        }
    }
    let text = |error: SetupError| error.to_string();
    if setup.installed().map_err(text)?.is_empty() {
        return Ok(());
    }
    let catalogue = setup.load_installed_catalogue().map_err(text)?;
    out.rows = match setup.updates(&catalogue, pack.as_deref()) {
        Ok(rows) => rows,
        Err(error) => {
            // The apps themselves are fine, so still list them.
            let rows = setup.updates(&catalogue, None).map_err(text)?;
            out.problem = Some(("This pack cannot be used", error.to_string()));
            rows
        }
    };
    Ok(())
}

fn paths() -> Result<Paths, String> {
    Paths::for_current_user().ok_or_else(|| "Windows did not say where apps go.".into())
}

/// This window can't close itself in the middle of its own work.
const SELF: &str = "updates";

fn change(root: &Path, id: &str, reopen: bool, step: impl FnOnce()) -> ChangeOver {
    let root = root.join(id);
    if id == SELF {
        return ChangeOver::StillOpen;
    }
    match Running::find(&root) {
        None => ChangeOver::NotOpen,
        Some(app) if app.stays() || !reopen => ChangeOver::StillOpen,
        Some(_) => {
            step();
            change_over(&root)
        }
    }
}

impl Panel for Window {
    fn event(&mut self, view: &View, event: Event) {
        match event {
            Event::Start => self.start(view, Job::Check),
            Event::Wake => self.read(view),
            Event::Selected => self.buttons(view),
            Event::Button(ALL) => {
                let ready = self.rows.iter().filter(|row| row.has_update());
                let apps = ready
                    .map(|row| (row.id.clone(), row.name.clone()))
                    .collect();
                self.update(view, apps);
            }
            Event::Button(ONE) | Event::Open(_) => {
                if let Some(row) = self.selected(view).filter(|row| row.has_update()) {
                    let app = (row.id.clone(), row.name.clone());
                    self.update(view, vec![app]);
                }
            }
            Event::Button(BACK) => self.go_back(view),
            Event::Button(PACK) => {
                if let Some(folder) = view.choose_folder("Choose a LyfeOS pack folder") {
                    self.choose(view, folder);
                }
            }
            Event::Files(paths) => {
                if let Some(folder) = paths.into_iter().next() {
                    self.choose(view, folder);
                }
            }
            _ => {}
        }
    }

    fn closing(&mut self, view: &View) -> bool {
        self.stop.store(true, Ordering::SeqCst);
        if self.work.is_some() {
            view.say("Closing after this app is finished");
        }
        self.work.is_none()
    }
}

impl Window {
    fn selected(&self, view: &View) -> Option<&UpdateRow> {
        self.rows.get(view.selected()?)
    }

    /// Asks once about all the apps that are open.
    fn update(&mut self, view: &View, apps: Vec<(String, String)>) {
        if self.work.is_some() {
            return;
        }
        if session_core::game_runs() {
            // Nothing to ask: it only says that updates wait.
            return self.start(view, Job::Update(apps, false));
        }
        let closes = |id: &str| {
            let running = |paths: Paths| Running::find(&paths.app_root(id));
            let app = paths().ok().and_then(running);
            id != SELF && app.is_some_and(|app| !app.stays())
        };
        let open: Vec<String> = apps
            .iter()
            .filter(|(id, _)| closes(id))
            .map(|(_, name)| name.clone())
            .collect();
        let question = format!(
            "Open now: {}.\n\nClose them now and open them again on the new version? An app with unsaved work keeps it or asks you first.\n\nWith No, they change the next time you open them.",
            names(&open)
        );
        let reopen = if open.is_empty() {
            Some(true)
        } else {
            view.confirm_or_cancel(&question)
        };
        if let Some(reopen) = reopen {
            self.start(view, Job::Update(apps, reopen));
        }
    }

    fn start(&mut self, view: &View, job: Job) {
        if self.work.is_some() {
            return;
        }
        let (sender, messages) = channel();
        let (waker, stop, pack) = (view.waker(), self.stop.clone(), self.pack.clone());
        if matches!(job, Job::Check) {
            view.headline("Checking your apps");
        }
        view.say("");
        std::thread::spawn(move || {
            let step = |text| {
                let _ = sender.send(Message::Step(text));
                waker.wake();
            };
            let _ = sender.send(Message::Done(work(job, pack, &stop, &step)));
            waker.wake();
        });
        self.work = Some(messages);
        self.buttons(view);
    }

    fn read(&mut self, view: &View) {
        while let Some(message) = self.work.as_ref().and_then(|work| work.try_recv().ok()) {
            match message {
                Message::Step(text) => view.headline(&text),
                Message::Done(outcome) => {
                    self.work = None;
                    if self.stop.load(Ordering::SeqCst) {
                        view.close();
                        return;
                    }
                    self.show(view, outcome);
                }
            }
        }
    }

    fn show(&mut self, view: &View, outcome: Outcome) {
        let chosen = self.selected(view).map(|row| row.id.clone());
        self.rows = outcome.rows;
        let (top, said) = match outcome.problem {
            None => (headline(&self.rows, self.pack.is_some()), outcome.said),
            Some((what, why)) => (what.to_owned(), why),
        };
        view.headline(&top);
        let from = match &self.pack {
            Some(pack) => format!(
                "From {}. Windows Update is separate.",
                pack.file_name()
                    .unwrap_or(pack.as_os_str())
                    .to_string_lossy()
            ),
            None => "Updates come in a LyfeOS pack folder. Choose one, or drop it here.".into(),
        };
        view.say(if said.is_empty() { &from } else { &said });
        view.set_empty(
            "No apps yet",
            "Install some with setup.exe from a LyfeOS pack.",
            false,
        );
        view.set_items(self.rows.iter().map(|row| {
            let failed = outcome.failed.iter().find(|(id, _)| *id == row.id);
            Item {
                title: row.name.clone(),
                detail: failed.map_or_else(|| note(row), |(_, why)| format!("Not updated. {why}")),
                badge: Some(("paper", Mark::Logo(IconKind::for_app(&row.id)))),
                end: End::Text(versions(row)),
            }
        }));
        let place = |id| self.rows.iter().position(|row| row.id == id);
        if !self.rows.is_empty() {
            view.select(chosen.and_then(place).unwrap_or(0));
        }
        self.buttons(view);
    }

    fn buttons(&self, view: &View) {
        let idle = self.work.is_none();
        let row = self.selected(view);
        view.enable(ALL, idle && self.rows.iter().any(UpdateRow::has_update));
        view.enable(ONE, idle && row.is_some_and(UpdateRow::has_update));
        view.enable(BACK, idle && row.is_some_and(|row| row.previous.is_some()));
        view.enable(PACK, idle);
    }

    fn go_back(&mut self, view: &View) {
        let Some(row) = self.selected(view).filter(|_| self.work.is_none()) else {
            return;
        };
        let Some(previous) = &row.previous else {
            return;
        };
        let question = format!(
            "Go back to {} {previous}?\n\nIf it is open, it may close and open again. Your data and settings stay. You can update again any time.",
            row.name
        );
        let job = Job::GoBack(row.id.clone(), row.name.clone());
        if view.confirm(&question) {
            self.start(view, job);
        }
    }

    fn choose(&mut self, view: &View, folder: PathBuf) {
        if self.work.is_some() {
            return;
        }
        if !is_pack(&folder) {
            view.say("That folder is not a LyfeOS pack. Pick the one with setup.exe in it.");
            return;
        }
        self.pack = Some(folder);
        self.start(view, Job::Check);
    }
}
