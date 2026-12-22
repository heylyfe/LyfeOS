use design_tokens::ui::win32::panel::{self, Event, Panel, Spec, View};
use design_tokens::ui::win32::IconKind;
use recovery::snapshot::{self, Place, Snapshot};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

static SPEC: Spec = Spec {
    class: "LyfeOS.Recovery.Window",
    title: "Recovery",
    icon: IconKind::Recovery,
    size: (560, 420),
    intro: "A snapshot keeps a copy of your LyfeOS notes, events, clipboard and settings.",
    fields: &[],
    list: "Snapshots",
    buttons: &["Take snapshot", "Restore", "Open folder"],
    single: true,
};
const TAKE: usize = 0;
const RESTORE: usize = 1;
const FOLDER: usize = 2;

enum Message {
    Copying(String),
    Done(io::Result<String>),
}

struct Window {
    places: Vec<Place>,
    root: PathBuf,
    snapshots: Vec<Snapshot>,
    work: Option<Receiver<Message>>,
    close_after: bool,
}

pub fn run() -> Result<(), String> {
    let folder = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .ok_or_else(|| format!("{name} is not set"))
    };
    let local = folder("LOCALAPPDATA")?;
    let window = Window {
        places: snapshot::places(&folder("APPDATA")?, &local, &folder("USERPROFILE")?),
        // Not in Documents: clipboard history should not sync to a cloud.
        root: local.join("LyfeOS Snapshots"),
        snapshots: Vec::new(),
        work: None,
        close_after: false,
    };
    panel::run(&SPEC, Box::new(window))
}

impl Panel for Window {
    fn event(&mut self, view: &View, event: Event) {
        match event {
            Event::Start => self.refresh(view),
            Event::Wake => self.read_messages(view),
            Event::Button(FOLDER) => self.open_folder(view),
            _ if self.work.is_some() => {}
            Event::Button(TAKE) => self.take(view),
            Event::Button(RESTORE) | Event::Open(_) => self.restore(view),
            Event::Selected => self.buttons(view),
            _ => {}
        }
    }

    fn closing(&mut self, view: &View) -> bool {
        if self.work.is_some() {
            // Stopping half way would leave a copy to clean up.
            self.close_after = true;
            view.say("Closing when this is finished");
        }
        self.work.is_none()
    }
}

impl Window {
    fn buttons(&self, view: &View) {
        let idle = self.work.is_none();
        view.enable(TAKE, idle);
        view.enable(RESTORE, idle && view.selected().is_some());
        view.enable(FOLDER, !self.snapshots.is_empty());
    }

    fn refresh(&mut self, view: &View) {
        match snapshot::list(&self.root) {
            Ok(snapshots) => self.snapshots = snapshots,
            Err(error) => view.say(&format!("Could not read the snapshots: {error}")),
        }
        let about: Vec<_> = self
            .snapshots
            .iter()
            .map(|one| format!("{} files, {}", one.files, size(one.bytes)))
            .collect();
        let rows = self.snapshots.iter().zip(&about);
        view.set_rows(rows.map(|(one, about)| (one.name.as_str(), about.as_str())));
        self.buttons(view);
    }

    fn take(&mut self, view: &View) {
        let (places, root) = (self.places.clone(), self.root.clone());
        self.start(view, move |progress| {
            let taken = snapshot::take(&places, &root, &now(), progress)?;
            Ok(format!("Saved {} files.", taken.files))
        });
    }

    fn restore(&mut self, view: &View) {
        let Some(chosen) = view.selected().and_then(|row| self.snapshots.get(row)) else {
            return;
        };
        let name = chosen.name.clone();
        let question = format!(
            "Go back to {name}?\n\nYour notes, events, clipboard and settings return to how they were then. What you have now is saved as a new snapshot first.\n\nClose the other LyfeOS apps before you continue, also Helper beside the clock."
        );
        if !view.confirm(&question) {
            return;
        }
        let (places, root) = (self.places.clone(), self.root.clone());
        self.start(view, move |progress| {
            let before = format!("{} before restore", now());
            snapshot::take(&places, &root, &before, progress)?;
            snapshot::restore(&places, &root, &name, progress)?;
            Ok(format!("Back to {name}. To undo it, restore {before}."))
        });
    }

    fn open_folder(&self, view: &View) {
        let opened = std::process::Command::new("explorer.exe")
            .arg(&self.root)
            .spawn();
        if let Err(error) = opened {
            view.say(&format!("Could not open the folder: {error}"));
        }
    }

    fn start(
        &mut self,
        view: &View,
        work: impl FnOnce(&mut dyn FnMut(&Path)) -> io::Result<String> + Send + 'static,
    ) {
        let (sender, messages) = channel();
        let waker = view.waker();
        std::thread::spawn(move || {
            let mut shown: Option<Instant> = None;
            let mut progress = |path: &Path| {
                if shown.is_none_or(|shown| shown.elapsed() > Duration::from_millis(100)) {
                    shown = Some(Instant::now());
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    if sender.send(Message::Copying(name.into_owned())).is_ok() {
                        waker.wake();
                    }
                }
            };
            let result = work(&mut progress);
            if sender.send(Message::Done(result)).is_ok() {
                waker.wake();
            }
        });
        self.work = Some(messages);
        view.say("Copying");
        self.buttons(view);
    }

    fn read_messages(&mut self, view: &View) {
        while let Some(message) = self.work.as_ref().and_then(|work| work.try_recv().ok()) {
            match message {
                Message::Copying(name) => view.say(&format!("Copying {name}")),
                Message::Done(result) => {
                    self.work = None;
                    self.refresh(view);
                    view.say(&match result {
                        Ok(text) => text,
                        Err(error) => format!("Stopped: {error}"),
                    });
                    if self.close_after {
                        view.close();
                    }
                }
            }
        }
    }
}

/// Sorts by time, and has no characters that file names refuse.
#[allow(unsafe_code)]
fn now() -> String {
    let mut time = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut time) };
    format!(
        "{}-{:02}-{:02} {:02}.{:02}.{:02}",
        time.wYear, time.wMonth, time.wDay, time.wHour, time.wMinute, time.wSecond
    )
}

fn size(bytes: u64) -> String {
    match bytes {
        0..1_048_576 => format!("{} KB", bytes.div_ceil(1024)),
        1_048_576..1_073_741_824 => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
        _ => format!("{:.2} GB", bytes as f64 / 1_073_741_824.0),
    }
}
