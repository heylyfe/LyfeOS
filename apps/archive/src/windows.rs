use archive::{
    create_zip, extract_archive_with_control, list_archive, ArchiveError, ExtractionControl,
    ExtractionLimits, ExtractionOptions, ExtractionPhase, ExtractionProgress, ListedEntry,
    OverwriteBehavior, OverwriteDecision, Password,
};
use design_tokens::ui::win32::panel::{self, Event, Field, Panel, Spec, View, Waker};
use design_tokens::ui::win32::IconKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

static SPEC: Spec = Spec {
    class: "LyfeOS.Archive.Window",
    title: "Archive",
    icon: IconKind::Archive,
    size: (620, 480),
    intro: "Drop an archive here to open it, or drop files and folders to make a zip.",
    fields: &[Field {
        label: "Password",
        secret: true,
    }],
    list: "Contents",
    buttons: &[
        "Open archive",
        "Extract to",
        "Add files",
        "Add folder",
        "Save zip",
    ],
    single: false,
};
const OPEN: usize = 0;
const EXTRACT: usize = 1;
const ADD_FILES: usize = 2;
const ADD_FOLDER: usize = 3;
const SAVE: usize = 4;
const ARCHIVES: &[(&str, &str)] = &[
    ("Archives", "*.zip;*.7z;*.tar;*.gz;*.tgz"),
    ("All files", "*.*"),
];

enum Message {
    Progress(String),
    /// The answer goes back to the waiting worker.
    Exists(PathBuf, Sender<Option<bool>>),
    Done(Result<Outcome, ArchiveError>),
}

enum Outcome {
    Listed(Vec<ListedEntry>),
    Said(String),
}

#[derive(Default)]
struct Window {
    start: Option<PathBuf>,
    /// The archive being looked at. Otherwise `sources` go in a new zip.
    archive: Option<PathBuf>,
    sources: Vec<PathBuf>,
    work: Option<Work>,
    close_after: bool,
}

struct Work {
    messages: Receiver<Message>,
    stop: Arc<AtomicBool>,
}

pub fn run(file: Option<PathBuf>) -> Result<(), String> {
    panel::run(
        &SPEC,
        Box::new(Window {
            start: file,
            ..Default::default()
        }),
    )
}

impl Panel for Window {
    fn event(&mut self, view: &View, event: Event) {
        match event {
            Event::Start => {
                if let Some(file) = self.start.take() {
                    self.open(view, file);
                }
                self.buttons(view);
            }
            Event::Wake => self.read_messages(view),
            Event::Button(OPEN) if self.work.is_some() => self.stop(view),
            _ if self.work.is_some() => {}
            Event::Button(OPEN) => {
                if let Some(file) = view.open_files("Open an archive", ARCHIVES, false).pop() {
                    self.open(view, file);
                }
            }
            Event::Button(EXTRACT) => self.extract(view),
            Event::Button(ADD_FILES) => {
                let files = view.open_files("Add files", &[("All files", "*.*")], true);
                self.add(view, files);
            }
            Event::Button(ADD_FOLDER) => {
                let folder = view.choose_folder("Add a folder to the new zip");
                self.add(view, folder.into_iter().collect());
            }
            Event::Button(SAVE) => self.save(view),
            Event::Submit(_) => {
                if let Some(archive) = self.archive.clone() {
                    self.open(view, archive);
                }
            }
            Event::Files(files) => match &files[..] {
                [file] if file.is_file() && archive::detect_format(file).is_ok() => {
                    self.open(view, file.clone());
                }
                _ => self.add(view, files),
            },
            _ => {}
        }
    }

    fn closing(&mut self, view: &View) -> bool {
        if self.work.is_some() {
            self.close_after = true;
            self.stop(view);
        }
        self.work.is_none()
    }
}

impl Window {
    fn buttons(&self, view: &View) {
        let idle = self.work.is_none();
        view.set_button(OPEN, if idle { "Open archive" } else { "Stop" });
        view.enable(EXTRACT, idle && self.archive.is_some());
        view.enable(ADD_FILES, idle);
        view.enable(ADD_FOLDER, idle);
        view.enable(SAVE, idle && !self.sources.is_empty());
    }

    fn options(&self, view: &View) -> ExtractionOptions {
        let password = view.field(0);
        let limits = ExtractionLimits::default();
        ExtractionOptions {
            overwrite: OverwriteBehavior::Replace,
            password: (!password.is_empty()).then_some(Password(password)),
            // One big video is normal; the total still stops zip bombs.
            limits: ExtractionLimits {
                max_entry_size_bytes: limits.max_total_size_bytes,
                ..limits
            },
            ..Default::default()
        }
    }

    fn open(&mut self, view: &View, file: PathBuf) {
        // The path may come from the command line or from Explorer.
        let file = std::path::absolute(&file).unwrap_or(file);
        if self.archive.as_ref() != Some(&file) && self.archive.is_some() {
            view.set_field(0, "");
        }
        self.sources.clear();
        view.set_rows([]);
        view.say("Reading");
        let options = self.options(view);
        self.archive = Some(file.clone());
        // Listing a big tar.gz means unpacking all of it.
        self.start_work(view, move |_| {
            list_archive(&file, &options).map(Outcome::Listed)
        });
    }

    fn ask_password(&self, view: &View, error: &ArchiveError) {
        if is_locked(error) {
            view.focus_field(0);
            view.say(match error {
                ArchiveError::Encrypted { .. } => {
                    "This archive is locked. Type its password, then press Enter."
                }
                _ => "That password does not open it, or the archive is damaged.",
            });
        }
    }

    fn add(&mut self, view: &View, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        self.archive = None;
        for path in paths {
            if !self.sources.contains(&path) {
                self.sources.push(path);
            }
        }
        let rows: Vec<_> = self
            .sources
            .iter()
            .map(|path| {
                let what = match path.metadata() {
                    Ok(metadata) if metadata.is_dir() => "Folder".to_owned(),
                    Ok(metadata) => size(metadata.len()),
                    Err(_) => "Missing".to_owned(),
                };
                (path.display().to_string(), what)
            })
            .collect();
        view.set_rows(
            rows.iter()
                .map(|(name, what)| (name.as_str(), what.as_str())),
        );
        view.say("Choose Save zip when everything is here. The originals stay where they are.");
        self.buttons(view);
    }

    fn save(&mut self, view: &View) {
        let first = file_name(&self.sources[0]);
        let stem = Path::new(&first).file_stem().unwrap_or_default();
        let name = format!("{}.zip", stem.to_string_lossy());
        let Some(output) = view.save_file("Save the new zip", &[("Zip", "*.zip")], &name) else {
            return;
        };
        let sources = self.sources.clone();
        self.start_work(view, move |control| {
            // Windows already asked before an existing file could be chosen.
            let files = create_zip(&output, &sources, true, control)?;
            Ok(Outcome::Said(format!(
                "Saved {} with {files} files.",
                file_name(&output)
            )))
        });
    }

    fn extract(&mut self, view: &View) {
        let Some(archive) = self.archive.clone() else {
            return;
        };
        let title = format!("Extract {} into this folder", file_name(&archive));
        let Some(folder) = view.choose_folder(&title) else {
            return;
        };
        let options = self.options(view);
        self.start_work(view, move |control| {
            let report = extract_archive_with_control(&archive, &folder, &options, control)?;
            let mut text = format!(
                "Extracted {} files into {}.",
                report.entries.len(),
                folder.display()
            );
            if !report.skipped.is_empty() {
                text += &format!(" Left out {}.", report.skipped.len());
            }
            Ok(Outcome::Said(text))
        });
    }

    fn start_work(
        &mut self,
        view: &View,
        work: impl FnOnce(&mut Control) -> Result<Outcome, ArchiveError> + Send + 'static,
    ) {
        let (sender, messages) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let mut control = Control {
            sender,
            waker: view.waker(),
            stop: stop.clone(),
            shown: None,
        };
        std::thread::spawn(move || {
            let result = work(&mut control);
            control.send(Message::Done(result));
        });
        self.work = Some(Work { messages, stop });
        self.buttons(view);
    }

    fn stop(&self, view: &View) {
        if let Some(work) = &self.work {
            work.stop.store(true, Ordering::Relaxed);
            view.say("Stopping");
        }
    }

    fn read_messages(&mut self, view: &View) {
        while let Some(message) = self
            .work
            .as_ref()
            .and_then(|work| work.messages.try_recv().ok())
        {
            match message {
                Message::Progress(text) => view.say(&text),
                Message::Exists(path, answer) => {
                    let question = format!(
                        "{} is already there.\n\nReplace it? No keeps the one you have.",
                        path.display()
                    );
                    let _ = answer.send(view.confirm_or_cancel(&question));
                }
                Message::Done(result) => {
                    self.work = None;
                    match result {
                        Ok(Outcome::Said(text)) => view.say(&text),
                        Ok(Outcome::Listed(entries)) => {
                            let sizes: Vec<_> = entries.iter().map(entry_size).collect();
                            let rows = entries.iter().zip(&sizes);
                            let rows = rows.map(|(entry, size)| (&*entry.name, size.as_str()));
                            view.set_rows(rows);
                            let name = self.archive.as_deref().map(file_name);
                            view.say(&format!(
                                "{}: {} items",
                                name.unwrap_or_default(),
                                entries.len()
                            ));
                        }
                        Err(ArchiveError::Cancelled) => {
                            view.say("Stopped. Files that were already finished are kept.");
                        }
                        Err(error) => {
                            view.say(&format!("Stopped: {error}"));
                            self.ask_password(view, &error);
                        }
                    }
                    self.buttons(view);
                    if self.close_after {
                        view.close();
                    }
                }
            }
        }
    }
}

struct Control {
    sender: Sender<Message>,
    waker: Waker,
    stop: Arc<AtomicBool>,
    shown: Option<Instant>,
}

impl Control {
    fn send(&self, message: Message) {
        // Nobody reads this any more once the window is gone.
        if self.sender.send(message).is_ok() {
            self.waker.wake();
        }
    }
}

impl ExtractionControl for Control {
    fn progress(&mut self, progress: ExtractionProgress<'_>) -> Result<(), ArchiveError> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(ArchiveError::Cancelled);
        }
        let due = self
            .shown
            .is_none_or(|shown| shown.elapsed() > Duration::from_millis(100));
        if due {
            self.shown = Some(Instant::now());
            let percent = progress.total_percent().unwrap_or(0.0);
            self.send(Message::Progress(match progress.phase {
                ExtractionPhase::Hashing | ExtractionPhase::Planning => "Checking".to_owned(),
                _ => format!("{percent:.0}%  {}", progress.current_entry.unwrap_or("")),
            }));
        }
        Ok(())
    }

    fn confirm_overwrite(&mut self, path: &Path) -> Result<OverwriteDecision, ArchiveError> {
        let (sender, answer) = channel();
        self.send(Message::Exists(path.to_path_buf(), sender));
        match answer.recv() {
            Ok(Some(true)) => Ok(OverwriteDecision::Replace),
            Ok(Some(false)) => Ok(OverwriteDecision::Skip),
            Ok(None) | Err(_) => Err(ArchiveError::Cancelled),
        }
    }
}

fn is_locked(error: &ArchiveError) -> bool {
    matches!(
        error,
        ArchiveError::Encrypted { .. } | ArchiveError::WrongPassword { .. }
    )
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

fn entry_size(entry: &ListedEntry) -> String {
    if entry.name.ends_with('/') {
        "Folder".to_owned()
    } else {
        size(entry.size)
    }
}

fn size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{:.0} KB", bytes as f64 / 1024.0),
        1_048_576..1_073_741_824 => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
        _ => format!("{:.2} GB", bytes as f64 / 1_073_741_824.0),
    }
}
