use crate::{headline, is_pack, newest_pack, note, sort, versions};
use design_tokens::ui::win32::panel::{self, Event, Panel, Spec, View};
use design_tokens::ui::win32::IconKind;
use setup::{lock, Paths, Setup, SetupError, SystemHost, UpdateRow, UpdaterReleases};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

static SPEC: Spec = Spec {
    class: "LyfeOS.Updates.Window",
    title: "Updates",
    icon: IconKind::Updates,
    size: (640, 560),
    intro: "",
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
    /// Id and name of each app.
    Update(Vec<(String, String)>),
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
    panel::run_cards(&SPEC, Box::new(window))
}

fn icon(id: &str) -> Option<IconKind> {
    Some(match id {
        "archive" => IconKind::Archive,
        "browser-setup" => IconKind::Browser,
        "calculator" => IconKind::Calculator,
        "calendar" => IconKind::Calendar,
        "clock" => IconKind::Clock,
        "control-centre" | "helper" | "network" => IconKind::Controls,
        "mail" => IconKind::Mail,
        "notes" => IconKind::Notes,
        "packages" => IconKind::Packages,
        "recovery" => IconKind::Recovery,
        "settings" => IconKind::Settings,
        "updates" => IconKind::Updates,
        _ => return None,
    })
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
    let paths = Paths::for_current_user().ok_or("Windows did not say where apps go.")?;
    let setup = Setup::new(SystemHost, UpdaterReleases::built_in()?, paths);
    match job {
        Job::Check => {}
        Job::Update(apps) => {
            let pack = pack.as_deref().ok_or("Choose a pack first.")?;
            let mut done = 0;
            for (index, (id, name)) in apps.iter().enumerate() {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                step(format!("Updating {name}, {} of {}", index + 1, apps.len()));
                match setup.update_app(id, pack) {
                    Ok(_) => done += 1,
                    Err(error) => out.failed.push((id.clone(), error.to_string())),
                }
            }
            out.said = match out.failed.len() {
                0 => format!("Updated {done}. Open apps change the next time you start them."),
                failed => {
                    format!("Updated {done}. Not updated: {failed}, still working as before.")
                }
            };
        }
        Job::GoBack(id, name) => {
            step(format!("Going back with {name}"));
            out.said = match setup.go_back(&id) {
                Ok(version) => {
                    format!("{name} is back on {version}. Close and open it to use that.")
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
                self.start(view, Job::Update(apps));
            }
            Event::Button(ONE) | Event::Open(_) => {
                if let Some(row) = self.selected(view).filter(|row| row.has_update()) {
                    let app = (row.id.clone(), row.name.clone());
                    self.start(view, Job::Update(vec![app]));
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
        match outcome.problem {
            None => {
                view.headline(&headline(&self.rows, self.pack.is_some()));
                view.say(&outcome.said);
            }
            Some((what, why)) => {
                view.headline(what);
                view.say(&why);
            }
        }
        view.intro(&match &self.pack {
            Some(pack) => format!(
                "From {}. Windows Update is separate.",
                pack.file_name()
                    .unwrap_or(pack.as_os_str())
                    .to_string_lossy()
            ),
            None => "Updates come in a LyfeOS pack folder. Choose one, or drop it here.".into(),
        });
        let texts = self.rows.iter().map(|row| {
            let failed = outcome.failed.iter().find(|(id, _)| *id == row.id);
            let note = failed.map_or_else(|| note(row), |(_, why)| format!("Not updated. {why}"));
            (note, versions(row))
        });
        let texts: Vec<_> = texts.collect();
        let cards = self.rows.iter().zip(&texts);
        view.set_cards(cards.map(|(row, (note, versions))| {
            (
                row.name.as_str(),
                note.as_str(),
                versions.as_str(),
                icon(&row.id),
            )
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
            "Go back to {} {previous}?\n\nYour data and settings stay. You can update again any time.",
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
