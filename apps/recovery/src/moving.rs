//! The window "Move to a new Windows": copies the person's things to another
//! drive before Windows is installed again, and puts them back after.

use crate::windows::{now, size};
use design_tokens::ui::win32::panel::{self, End, Event, Item, Mark, Panel, Spec, View};
use design_tokens::ui::win32::IconKind;
use recovery::snapshot::Place;
use recovery::things::{self, Folder, Report, Size, Watch};
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows_sys::core::GUID;
use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetLogicalDrives};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Shell as shell;

static SPEC: Spec = Spec {
    class: "LyfeOS.Recovery.Move",
    title: "Move to a new Windows",
    icon: IconKind::Recovery,
    size: (600, 680),
    intro: "Copy your things to another drive before you install Windows or LyfeOS again.",
    fields: &[],
    list: "What comes along",
    buttons: &["Copy to a drive", "Add a folder", "Put back"],
    single: true,
};
const COPY: usize = 0;
const ADD: usize = 1;
const BACK: usize = 2;
/// The two rows above the folders.
const ALWAYS: usize = 2;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

enum Message {
    Measured(PathBuf, Size),
    Copying(String),
    Packed(io::Result<(PathBuf, Report)>),
    Back(io::Result<Report>, PathBuf),
}

struct Row {
    folder: Folder,
    on: bool,
    size: Option<Size>,
}

struct Window {
    places: Vec<Place>,
    snapshots: PathBuf,
    local: PathBuf,
    documents: PathBuf,
    rows: Vec<Row>,
    /// A copy on another drive, to put back.
    found: Option<PathBuf>,
    messages: Vec<Receiver<Message>>,
    working: bool,
    stop: Arc<AtomicBool>,
    close_after: bool,
}

/// Opens the window. With `offer` only when another drive holds a copy, which
/// is what Setup asks on a new Windows.
pub fn run(offer: bool) -> Result<(), String> {
    let (places, local) = crate::windows::places()?;
    let system = system_drive();
    let found = drives()
        .into_iter()
        .filter(|drive| *drive != system)
        .find_map(|drive| things::find(&drive).into_iter().next());
    if offer && found.is_none() {
        return Ok(());
    }
    let known = known();
    let documents = known.iter().find(|one| one.name == "Documents");
    let documents = documents.ok_or("Windows has no Documents folder")?;
    let window = Window {
        places,
        snapshots: local.join(crate::windows::SNAPSHOTS),
        local,
        documents: documents.path.clone(),
        rows: known
            .into_iter()
            .map(|folder| Row {
                // Mostly installers, and often the largest.
                on: folder.name != "Downloads",
                folder,
                size: None,
            })
            .collect(),
        found: found.filter(|_| offer),
        messages: Vec::new(),
        working: false,
        stop: Arc::new(AtomicBool::new(false)),
        close_after: false,
    };
    panel::run(&SPEC, Box::new(window))
}

impl Panel for Window {
    fn event(&mut self, view: &View, event: Event) {
        match event {
            Event::Start => {
                let folders = self.rows.iter().map(|row| row.folder.path.clone());
                self.measure(view, folders.collect());
                self.show(view);
            }
            Event::Wake => self.read_messages(view),
            _ if self.working => {}
            Event::Button(COPY) if self.found.is_some() => {
                self.found = None;
                self.show(view);
            }
            Event::Button(COPY) => self.copy(view),
            Event::Button(ADD) => self.add(view),
            Event::Button(BACK) => self.put_back(view),
            Event::Open(row) if self.found.is_none() => {
                if let Some(row) = row.checked_sub(ALWAYS).and_then(|at| self.rows.get_mut(at)) {
                    row.on = !row.on;
                    self.show(view);
                }
            }
            _ => {}
        }
    }

    fn closing(&mut self, view: &View) -> bool {
        if !self.working {
            self.stop.store(true, Ordering::Relaxed);
            return true;
        }
        let question =
            "Stop copying?\n\nThe copy is not complete then. Nothing on this PC is lost.";
        if !self.close_after && view.confirm(question) {
            self.stop.store(true, Ordering::Relaxed);
            self.close_after = true;
            view.say("Closing after this file");
        }
        false
    }
}

impl Window {
    fn show(&self, view: &View) {
        let idle = !self.working;
        view.enable(COPY, idle);
        view.enable(ADD, idle);
        view.enable(BACK, idle);
        view.show_button(ADD, self.found.is_none());
        let selected = view.selected();
        let lyfeos = |end: &str| Item {
            title: "LyfeOS".into(),
            detail: "Your notes, events, clipboard and settings".into(),
            badge: Some(("sky", Mark::Check)),
            end: End::Text(end.into()),
        };
        let apps = |end: &str| Item {
            title: "The list of your apps".into(),
            detail: "Packages installs them again".into(),
            badge: Some(("sky", Mark::Check)),
            end: End::Text(end.into()),
        };
        if let Some(found) = &self.found {
            view.set_button(COPY, "Make a new copy");
            view.set_primary(BACK);
            view.headline("Your things are here. Put them back?");
            view.set_items([lyfeos(""), apps("")].into_iter().chain(
                things::folders(found).into_iter().map(|name| Item {
                    title: name,
                    detail: String::new(),
                    badge: Some(("butter", Mark::Folder)),
                    end: End::Text(String::new()),
                }),
            ));
            if idle {
                view.say(&format!("Found in {}", found.display()));
            }
            return;
        }
        view.set_button(COPY, "Copy to a drive");
        view.set_primary(COPY);
        let rows = self.rows.iter().map(|row| Item {
            title: row.folder.name.clone(),
            detail: match row.size {
                Some(all) if all.files == 0 => "Empty".into(),
                Some(all) if all.files == 1 => format!("{}, 1 file", size(all.bytes)),
                Some(all) => format!("{}, {} files", size(all.bytes), all.files),
                None => "Counting…".into(),
            },
            badge: Some(("butter", Mark::Folder)),
            end: End::Switch(row.on),
        });
        view.set_items([lyfeos("Always"), apps("Always")].into_iter().chain(rows));
        if let Some(row) = selected {
            view.select(row);
        }
        let counted = self.on().all(|row| row.size.is_some());
        view.headline(&match counted {
            true => format!("{} to copy", size(self.needed())),
            false => "Counting your files".into(),
        });
    }

    fn on(&self) -> impl Iterator<Item = &Row> {
        self.rows.iter().filter(|row| row.on)
    }

    fn needed(&self) -> u64 {
        self.on()
            .filter_map(|row| row.size)
            .map(|all| all.bytes)
            .sum()
    }

    fn measure(&mut self, view: &View, folders: Vec<PathBuf>) {
        let (sender, messages) = channel();
        let (waker, stop) = (view.waker(), self.stop.clone());
        let skip: Vec<PathBuf> = self.places.iter().map(|place| place.path.clone()).collect();
        std::thread::spawn(move || {
            for folder in folders {
                let size = things::measure(&folder, &skip, &stop);
                if sender.send(Message::Measured(folder, size)).is_err() {
                    return;
                }
                waker.wake();
            }
        });
        self.messages.push(messages);
    }

    fn add(&mut self, view: &View) {
        let Some(path) = view.choose_folder("Which folder should come along?") else {
            return;
        };
        if let Some(row) = self
            .rows
            .iter_mut()
            .find(|row| path.starts_with(&row.folder.path))
        {
            row.on = true;
            view.say(&format!("That is already in {}.", row.folder.name));
            return self.show(view);
        }
        let Some(name) = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
        else {
            return view.say("Pick a folder, not a whole drive.");
        };
        // Two folders of one name would become one.
        let taken = |name: &str| {
            let name = name.to_lowercase();
            self.rows
                .iter()
                .any(|row| row.folder.name.to_lowercase() == name)
        };
        let mut own = name.clone();
        let mut count = 2;
        while taken(&own) {
            own = format!("{name} {count}");
            count += 1;
        }
        self.rows.push(Row {
            folder: Folder {
                name: own,
                path: path.clone(),
            },
            on: true,
            size: None,
        });
        self.measure(view, vec![path]);
        self.show(view);
        view.select(ALWAYS + self.rows.len() - 1);
    }

    fn copy(&mut self, view: &View) {
        let Some(to) = view.choose_folder("Which drive should they go to?") else {
            return;
        };
        if to.starts_with(system_drive()) {
            return view.say("Pick another drive. A new Windows erases this one.");
        }
        let needed = self.needed();
        match free(&to) {
            Some(free) if free < needed => {
                return view.say(&format!(
                    "Not enough room: {} needed, {} free there. Switch a folder off, or pick another drive.",
                    size(needed),
                    size(free)
                ));
            }
            _ => {}
        }
        let question = format!(
            "Copy your things to {}?\n\nAnyone with that drive can read them. Not in it: the apps themselves, passwords in other apps, game saves outside these folders, and files that only OneDrive has.\n\nClose the other LyfeOS apps first, also Helper beside the clock.",
            to.display()
        );
        if !view.confirm(&question) {
            return;
        }
        let folders: Vec<Folder> = self.on().map(|row| row.folder.clone()).collect();
        let (places, local) = (self.places.clone(), self.local.clone());
        self.start(view, needed, move |watch| {
            let mut list = |file: &Path| list_apps(&local, file);
            let packed = things::pack(&places, &folders, &to, &now(), &mut list, watch);
            Message::Packed(packed)
        });
    }

    fn put_back(&mut self, view: &View) {
        let copy = match self.found.clone() {
            Some(copy) => copy,
            None => match view.choose_folder("Open the drive, then the folder LyfeOS things") {
                // The drive itself, or the folder on it.
                Some(at) => things::find(&at).into_iter().next().unwrap_or(at),
                None => return,
            },
        };
        let unfinished = if things::is_complete(&copy) {
            ""
        } else {
            "This copy is not complete.\n\n"
        };
        let question = format!(
            "{unfinished}Put back what is in {}?\n\nYour LyfeOS notes, events, clipboard and settings become those of the copy. A snapshot of now is saved first. No file in your folders is overwritten.\n\nClose the other LyfeOS apps first, also Helper beside the clock.",
            copy.display()
        );
        if !view.confirm(&question) {
            return;
        }
        let known = known();
        let (places, snapshots) = (self.places.clone(), self.snapshots.clone());
        let documents = self.documents.clone();
        let needed = things::read_size(&copy).map_or(0, |size| size.bytes);
        self.start(view, needed, move |watch| {
            let when = now();
            let back =
                things::put_back(&copy, &places, &known, &documents, &snapshots, &when, watch);
            Message::Back(back, copy)
        });
    }

    fn start(
        &mut self,
        view: &View,
        needed: u64,
        work: impl FnOnce(&mut Watch) -> Message + Send + 'static,
    ) {
        let (sender, messages) = channel();
        let (waker, stop) = (view.waker(), self.stop.clone());
        std::thread::spawn(move || {
            let mut shown: Option<Instant> = None;
            let mut progress = |path: &Path, bytes: u64| {
                if shown.is_none_or(|shown| shown.elapsed() > Duration::from_millis(100)) {
                    shown = Some(Instant::now());
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    let part = (bytes * 100).checked_div(needed).unwrap_or(0).min(100);
                    let words = format!("{part}%, {name}");
                    if sender.send(Message::Copying(words)).is_ok() {
                        waker.wake();
                    }
                }
            };
            let done = work(&mut Watch {
                stop: &stop,
                progress: &mut progress,
            });
            if sender.send(done).is_ok() {
                waker.wake();
            }
        });
        self.messages.push(messages);
        self.working = true;
        self.show(view);
        view.headline("Copying. Leave the drive plugged in");
        view.say("Starting");
    }

    fn read_messages(&mut self, view: &View) {
        let news: Vec<Message> = self
            .messages
            .iter()
            .flat_map(|one| one.try_iter())
            .collect();
        for message in news {
            match message {
                Message::Measured(path, size) => {
                    if let Some(row) = self.rows.iter_mut().find(|row| row.folder.path == path) {
                        row.size = Some(size);
                    }
                    if !self.working && self.found.is_none() {
                        self.show(view);
                    }
                }
                Message::Copying(words) => view.say(&words),
                Message::Packed(result) => {
                    self.done(view);
                    match result {
                        Ok((copy, report)) => {
                            view.headline("Your things are copied");
                            let place = copy.display();
                            view.say(&with_problems(&report, &format!("They are in {place}.")));
                        }
                        Err(error) => view.say(&format!("Stopped, not complete: {error}")),
                    }
                }
                Message::Back(result, copy) => {
                    self.done(view);
                    match result {
                        Ok(report) => {
                            self.found = None;
                            self.show(view);
                            view.headline("Your things are back");
                            let mut words = with_problems(&report, "Packages has your apps.");
                            let apps = copy.join(things::APPS);
                            if apps.is_file() {
                                if let Err(error) = packages(&self.local, &["my-pc"], &apps) {
                                    words = format!("Your list of apps did not open: {error}");
                                }
                            }
                            view.say(&words);
                        }
                        Err(error) => view.say(&format!("Stopped: {error}")),
                    }
                }
            }
        }
    }

    fn done(&mut self, view: &View) {
        self.working = false;
        self.show(view);
        if self.close_after {
            view.close();
        }
    }
}

fn with_problems(report: &Report, fine: &str) -> String {
    let mut words = format!("{} files. {fine}", report.copied.files);
    if report.online > 0 {
        words += &format!(" {} are only in OneDrive.", report.online);
    }
    if let Some(first) = report.problems.first() {
        words = format!("{} not copied. The first: {first}", report.problems.len());
    }
    words
}

/// Packages knows how to ask WinGet, and which apps it cannot bring back.
fn list_apps(local: &Path, file: &Path) -> io::Result<()> {
    let done = packages(local, &["my-pc", "save"], file)?.wait()?;
    if done.success() && file.is_file() {
        return Ok(());
    }
    Err(io::Error::other("WinGet did not give one"))
}

fn packages(local: &Path, args: &[&str], file: &Path) -> io::Result<std::process::Child> {
    // Not through its launcher, which ends before Packages does.
    let exe = setup_launcher::resolve(&local.join(r"Programs\LyfeOS\packages"));
    let exe = exe.map_err(|_| io::Error::other("Packages is not installed"))?;
    let mut run = Command::new(exe);
    run.args(args)
        .arg(file)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
}

/// The person's own folders, wherever Windows or OneDrive keeps them.
fn known() -> Vec<Folder> {
    let all: [(&str, &GUID); 6] = [
        ("Desktop", &shell::FOLDERID_Desktop),
        ("Documents", &shell::FOLDERID_Documents),
        ("Pictures", &shell::FOLDERID_Pictures),
        ("Music", &shell::FOLDERID_Music),
        ("Videos", &shell::FOLDERID_Videos),
        ("Downloads", &shell::FOLDERID_Downloads),
    ];
    all.into_iter()
        .filter_map(|(name, id)| {
            Some(Folder {
                name: name.into(),
                path: folder(id)?,
            })
        })
        .collect()
}

#[allow(unsafe_code)]
fn folder(id: &GUID) -> Option<PathBuf> {
    let mut text = std::ptr::null_mut();
    // SAFETY: Windows writes one string, read up to its zero and freed once.
    unsafe {
        let found = shell::SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut text) == 0;
        let path = found.then(|| {
            let length = (0..).take_while(|&at| *text.add(at) != 0).count();
            std::ffi::OsString::from_wide(std::slice::from_raw_parts(text, length)).into()
        });
        CoTaskMemFree(text.cast());
        path
    }
}

fn system_drive() -> PathBuf {
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    PathBuf::from(format!("{drive}\\"))
}

/// The drives with a letter, except A and B.
#[allow(unsafe_code)]
fn drives() -> Vec<PathBuf> {
    // SAFETY: takes nothing and returns a number.
    let there = unsafe { GetLogicalDrives() };
    let letters = ('C'..='Z').filter(|letter| there >> (*letter as u32 - 65) & 1 == 1);
    letters
        .map(|letter| PathBuf::from(format!("{letter}:\\")))
        .collect()
}

#[allow(unsafe_code)]
fn free(folder: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let folder: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0;
    let none = std::ptr::null_mut();
    // SAFETY: a zero-ended path and one number to write to.
    let known = unsafe { GetDiskFreeSpaceExW(folder.as_ptr(), &mut free, none, none) };
    (known != 0).then_some(free)
}
