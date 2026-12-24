use clap::{Parser, Subcommand};
use clipboard_history::{
    default_history_path, default_notepad_folder, default_pins_path, export_pin_bundle,
    import_pin_bundle, platform_clipboard, send_to_notepad_vault, CaptureOutcome, ClipboardContent,
    History, NotepadOutcome, PinDraft, PinStorage, PinStore, Storage, StorageError,
};
use std::error::Error;
use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};
use zeroize::Zeroizing;

const MAX_INPUT_BYTES: usize = 16 * 1024 * 1024;

#[derive(Parser)]
#[command(
    name = "clipboard",
    version,
    about = "Local-only clipboard history and pins"
)]
struct Cli {
    #[arg(long, global = true, default_value_os_t = default_history_path())]
    file: PathBuf,
    #[arg(long, global = true)]
    pins_file: Option<PathBuf>,
    /// Opens the popup when no command is given (the Start menu shortcut).
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    Capture {
        #[arg(long)]
        app: Option<String>,
        #[arg(long)]
        stdin: bool,
        #[arg(long)]
        encrypt: bool,
        /// Never ask for a passphrase: exit with code 3 when the store is encrypted
        #[arg(long)]
        background: bool,
    },
    List {
        #[arg(long, default_value = "")]
        query: String,
    },
    Show {
        id: u64,
    },
    Copy {
        id: u64,
    },
    #[command(
        about = "Save a history item as a new Markdown note in the Notepad vault",
        alias = "notepad-vault",
        alias = "send-to-notepad-vault"
    )]
    SendToNotepad {
        history_id: u64,
        #[arg(long)]
        folder: Option<PathBuf>,
        #[arg(long)]
        title: Option<String>,
    },
    Clear,
    #[command(about = "Clear all history entries; pins and categories are preserved")]
    ClearAll,
    ExcludeApp {
        name: String,
    },
    AllowApp {
        name: String,
    },
    Exclusions,
    Encrypt,
    Pin {
        history_id: u64,
        #[arg(long)]
        label: Option<String>,
        #[arg(long, default_value = "General")]
        category: String,
        #[arg(long)]
        allow_sensitive: bool,
    },
    PinCurrent {
        #[arg(long)]
        label: Option<String>,
        #[arg(long, default_value = "General")]
        category: String,
        #[arg(long)]
        app: Option<String>,
        #[arg(long)]
        allow_sensitive: bool,
    },
    Pins {
        #[arg(long, default_value = "")]
        query: String,
    },
    PastePin {
        id: u64,
    },
    EditPin {
        id: u64,
        #[arg(long)]
        label: Option<String>,
        #[arg(long)]
        category: Option<String>,
        #[arg(long)]
        text: Option<String>,
        #[arg(long)]
        allow_sensitive: bool,
    },
    MovePin {
        id: u64,
        #[arg(long)]
        category: String,
        #[arg(long)]
        position: usize,
    },
    DeletePin {
        id: u64,
    },
    CategoryAdd {
        name: String,
    },
    CategoryRename {
        id: u64,
        name: String,
    },
    CategoryMove {
        id: u64,
        position: usize,
    },
    CategoryDelete {
        id: u64,
    },
    PinsExport {
        path: PathBuf,
        #[arg(long)]
        encrypt: bool,
    },
    PinsImport {
        path: PathBuf,
        #[arg(long)]
        allow_sensitive: bool,
    },
    Popup {
        /// Open at once, register no hotkey, and exit when closed
        #[arg(long)]
        show: bool,
    },
}

struct Workspace {
    history: History,
    pins: PinStore,
    history_storage: Storage,
    pin_storage: PinStorage,
    passphrase: Option<Zeroizing<String>>,
}

impl Workspace {
    fn passphrase(&self) -> Option<&str> {
        self.passphrase
            .as_ref()
            .map(|passphrase| passphrase.as_str())
    }

    fn save_history(&self) -> Result<(), StorageError> {
        self.history_storage.save(&self.history, self.passphrase())
    }

    fn save_pins(&self) -> Result<(), StorageError> {
        self.pin_storage.save(&self.pins, self.passphrase())
    }
}

/// `capture --background` met an encrypted store and may not prompt.
#[derive(Debug)]
struct PassphraseNeeded;

impl std::fmt::Display for PassphraseNeeded {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the clipboard history is encrypted and needs its passphrase")
    }
}

impl Error for PassphraseNeeded {}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            if error.is::<PassphraseNeeded>() {
                return ExitCode::from(3);
            }
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let cli = Cli::parse();
    let pins_file = pins_file(&cli);
    let history_storage = Storage::new(&cli.file);
    let pin_storage = PinStorage::new(&pins_file);
    match cli.command.unwrap_or(Command::Popup { show: false }) {
        Command::Capture {
            app,
            stdin,
            encrypt,
            background,
        } => {
            if background && (history_storage.is_encrypted()? || pin_storage.is_encrypted()?) {
                return Err(PassphraseNeeded.into());
            }
            let mut workspace = load_workspace(&history_storage, &pin_storage, true, encrypt)?;
            let (content, detected_app) = if stdin {
                (ClipboardContent::Text(read_stdin()?), None)
            } else {
                let snapshot = platform_clipboard()
                    .read()?
                    .ok_or_else(|| invalid_input("clipboard does not contain supported content"))?;
                (snapshot.content, snapshot.source_app)
            };
            let source_app = app.or(detected_app);
            let outcome = workspace.history.capture_content(
                content,
                source_app.as_deref(),
                unix_time_ms()?,
            )?;
            match outcome {
                CaptureOutcome::Captured(id) => {
                    workspace.save_history()?;
                    println!("captured entry {id}");
                }
                CaptureOutcome::Duplicate(id) => {
                    workspace.save_history()?;
                    println!("duplicate of entry {id}");
                }
                CaptureOutcome::Excluded(reason) => println!("excluded: {reason}"),
            }
        }
        Command::List { query } => {
            let mut workspace = load_workspace(&history_storage, &pin_storage, true, false)?;
            if workspace.history.apply_retention(unix_time_ms()?) > 0 {
                workspace.save_history()?;
            }
            for id in workspace.history.search(&query) {
                let entry = workspace.history.entry(id).expect("search result exists");
                println!(
                    "{}\t{}\t{}\t{}",
                    entry.id,
                    entry.content.kind(),
                    entry.len(),
                    entry.source_app.as_deref().unwrap_or("-")
                );
            }
        }
        Command::Show { id } => {
            let workspace = load_workspace(&history_storage, &pin_storage, true, false)?;
            let entry = workspace
                .history
                .entry(id)
                .ok_or_else(|| invalid_input(format!("history entry {id} does not exist")))?;
            match &entry.content {
                ClipboardContent::Text(text) => println!("{text}"),
                ClipboardContent::RichText(rich) => println!("{}", rich.plain_text),
                ClipboardContent::Files(files) => {
                    for path in &files.paths {
                        println!("{path}");
                    }
                }
                ClipboardContent::Image(_) => {
                    return Err(invalid_input("image content is binary; use copy instead").into())
                }
            }
        }
        Command::Copy { id } => {
            let workspace = load_workspace(&history_storage, &pin_storage, true, false)?;
            let entry = workspace
                .history
                .entry(id)
                .ok_or_else(|| invalid_input(format!("history entry {id} does not exist")))?;
            platform_clipboard().write(&entry.content)?;
            println!("copied entry {id}");
        }
        Command::SendToNotepad {
            history_id,
            folder,
            title,
        } => {
            let workspace = load_workspace(&history_storage, &pin_storage, true, false)?;
            let entry = workspace.history.entry(history_id).ok_or_else(|| {
                invalid_input(format!("history entry {history_id} does not exist"))
            })?;
            let folder = match folder {
                Some(folder) => folder,
                None => default_notepad_folder()?,
            };
            let outcome = send_to_notepad_vault(
                entry,
                workspace.history.config(),
                &folder,
                title.as_deref(),
                unix_time_ms()?,
            )?;
            match outcome {
                NotepadOutcome::Created(path) => {
                    println!("created Notepad note {}", path.display())
                }
                NotepadOutcome::Skipped(reason) => println!("skipped: {reason}"),
            }
        }
        Command::Clear | Command::ClearAll => {
            if history_storage.clear()? {
                println!(
                    "removed {}; pins were preserved",
                    history_storage.path().display()
                );
            } else {
                println!("history is already clear; pins were preserved");
            }
        }
        Command::ExcludeApp { name } => {
            let mut workspace = load_workspace(&history_storage, &pin_storage, true, false)?;
            workspace.history.exclude_app(&name)?;
            workspace.save_history()?;
            println!("excluded application {name}");
        }
        Command::AllowApp { name } => {
            let mut workspace = load_workspace(&history_storage, &pin_storage, true, false)?;
            if workspace.history.allow_app(&name) {
                workspace.save_history()?;
                println!("allowed application {name}");
            } else {
                println!("application {name} was not excluded");
            }
        }
        Command::Exclusions => {
            let workspace = load_workspace(&history_storage, &pin_storage, true, false)?;
            for app in &workspace.history.config().excluded_apps {
                println!("{app}");
            }
        }
        Command::Encrypt => {
            let workspace = load_workspace(&history_storage, &pin_storage, true, true)?;
            workspace.save_history()?;
            workspace.save_pins()?;
            println!("encrypted history and pins");
        }
        Command::Pin {
            history_id,
            label,
            category,
            allow_sensitive,
        } => {
            let mut workspace = load_workspace(&history_storage, &pin_storage, true, false)?;
            let entry = workspace
                .history
                .entry(history_id)
                .ok_or_else(|| invalid_input("history entry does not exist"))?;
            let content = entry.content.clone();
            let source_app = entry.source_app.clone();
            let label = label.unwrap_or_else(|| content.summary(60));
            let policy = workspace.history.config().clone();
            let id = workspace.pins.create_pin(
                PinDraft::new(
                    content,
                    &label,
                    &category,
                    source_app.as_deref(),
                    unix_time_ms()?,
                )
                .allow_sensitive(allow_sensitive),
                &policy,
            )?;
            workspace.save_pins()?;
            println!("created pin {id}");
        }
        Command::PinCurrent {
            label,
            category,
            app,
            allow_sensitive,
        } => {
            let mut workspace = load_workspace(&history_storage, &pin_storage, true, false)?;
            let snapshot = platform_clipboard()
                .read()?
                .ok_or_else(|| invalid_input("clipboard does not contain supported content"))?;
            let source_app = app.or(snapshot.source_app);
            let label = label.unwrap_or_else(|| snapshot.content.summary(60));
            let policy = workspace.history.config().clone();
            let id = workspace.pins.create_pin(
                PinDraft::new(
                    snapshot.content,
                    &label,
                    &category,
                    source_app.as_deref(),
                    unix_time_ms()?,
                )
                .allow_sensitive(allow_sensitive),
                &policy,
            )?;
            workspace.save_pins()?;
            println!("created pin {id}");
        }
        Command::Pins { query } => {
            let workspace = load_workspace(&history_storage, &pin_storage, true, false)?;
            for id in workspace.pins.search(&query) {
                let pin = workspace.pins.pin(id).expect("search result exists");
                let category = workspace
                    .pins
                    .category(pin.category_id)
                    .map(|category| category.name.as_str())
                    .unwrap_or("-");
                println!(
                    "{}\t{}\t{}\t{}\t{}",
                    pin.id,
                    category,
                    pin.position,
                    pin.content.kind(),
                    pin.label
                );
            }
        }
        Command::PastePin { id } => {
            let workspace = load_workspace(&history_storage, &pin_storage, true, false)?;
            let pin = workspace
                .pins
                .pin(id)
                .ok_or_else(|| invalid_input("pin does not exist"))?;
            platform_clipboard().write(&pin.content)?;
            println!("pasted pin {id}");
        }
        Command::EditPin {
            id,
            label,
            category,
            text,
            allow_sensitive,
        } => {
            let mut workspace = load_workspace(&history_storage, &pin_storage, true, false)?;
            let pin = workspace
                .pins
                .pin(id)
                .ok_or_else(|| invalid_input("pin does not exist"))?;
            let old_label = pin.label.clone();
            let old_category = workspace
                .pins
                .category(pin.category_id)
                .map(|category| category.name.clone())
                .unwrap_or_else(|| "General".to_string());
            let source_app = pin.source_app.clone();
            let content = text
                .map(ClipboardContent::Text)
                .unwrap_or_else(|| pin.content.clone());
            let policy = workspace.history.config().clone();
            workspace.pins.update_pin(
                id,
                PinDraft::new(
                    content,
                    label.as_deref().unwrap_or(&old_label),
                    category.as_deref().unwrap_or(&old_category),
                    source_app.as_deref(),
                    unix_time_ms()?,
                )
                .allow_sensitive(allow_sensitive),
                &policy,
            )?;
            workspace.save_pins()?;
            println!("updated pin {id}");
        }
        Command::MovePin {
            id,
            category,
            position,
        } => {
            let mut workspace = load_workspace(&history_storage, &pin_storage, true, false)?;
            let category_id = category_id(&workspace.pins, &category)?;
            workspace
                .pins
                .move_pin(id, category_id, position, unix_time_ms()?)?;
            workspace.save_pins()?;
            println!("moved pin {id}");
        }
        Command::DeletePin { id } => {
            let mut workspace = load_workspace(&history_storage, &pin_storage, true, false)?;
            workspace.pins.delete_pin(id)?;
            workspace.save_pins()?;
            println!("deleted pin {id}");
        }
        Command::CategoryAdd { name } => {
            let mut workspace = load_workspace(&history_storage, &pin_storage, true, false)?;
            let id = workspace.pins.create_category(&name, unix_time_ms()?)?;
            workspace.save_pins()?;
            println!("created category {id}");
        }
        Command::CategoryRename { id, name } => {
            let mut workspace = load_workspace(&history_storage, &pin_storage, true, false)?;
            workspace.pins.rename_category(id, &name)?;
            workspace.save_pins()?;
            println!("renamed category {id}");
        }
        Command::CategoryMove { id, position } => {
            let mut workspace = load_workspace(&history_storage, &pin_storage, true, false)?;
            workspace.pins.move_category(id, position)?;
            workspace.save_pins()?;
            println!("moved category {id}");
        }
        Command::CategoryDelete { id } => {
            let mut workspace = load_workspace(&history_storage, &pin_storage, true, false)?;
            let moved = workspace.pins.delete_category(id)?;
            workspace.save_pins()?;
            println!("deleted category {id}; moved {moved} pins to General");
        }
        Command::PinsExport { path, encrypt } => {
            let workspace = load_workspace(&history_storage, &pin_storage, true, false)?;
            let bundle = workspace.pins.export_bundle()?;
            let passphrase = if encrypt {
                Some(Zeroizing::new(new_passphrase()?))
            } else {
                None
            };
            let passphrase_ref = passphrase.as_ref().map(|passphrase| passphrase.as_str());
            export_pin_bundle(&bundle, &path, passphrase_ref)?;
            if encrypt {
                println!("exported encrypted pins to {}", path.display());
            } else {
                println!("warning: exported plaintext pins to {}", path.display());
            }
        }
        Command::PinsImport {
            path,
            allow_sensitive,
        } => {
            let import_storage = PinStorage::new(&path);
            let import_passphrase = if import_storage.is_encrypted()? {
                Some(Zeroizing::new(prompt_passphrase("Import passphrase: ")?))
            } else {
                None
            };
            let import_passphrase_ref = import_passphrase
                .as_ref()
                .map(|passphrase| passphrase.as_str());
            let bundle = import_pin_bundle(&path, import_passphrase_ref)?;
            let mut workspace = load_workspace(&history_storage, &pin_storage, true, false)?;
            let policy = workspace.history.config().clone();
            let report =
                workspace
                    .pins
                    .import_bundle(&bundle, unix_time_ms()?, &policy, allow_sensitive)?;
            workspace.save_pins()?;
            println!(
                "imported {} pins and added {} categories",
                report.pins_added, report.categories_added
            );
        }
        Command::Popup { show } => {
            let workspace = load_workspace(&history_storage, &pin_storage, true, false)?;
            popup(workspace, show)?;
        }
    }
    Ok(())
}

fn load_workspace(
    history_storage: &Storage,
    pin_storage: &PinStorage,
    create: bool,
    encrypt: bool,
) -> Result<Workspace, Box<dyn Error>> {
    let history_encrypted = history_storage.is_encrypted()?;
    let pins_encrypted = pin_storage.is_encrypted()?;
    let passphrase = if history_encrypted || pins_encrypted {
        Some(Zeroizing::new(prompt_passphrase("Passphrase: ")?))
    } else if encrypt {
        Some(Zeroizing::new(new_passphrase()?))
    } else {
        None
    };
    let passphrase_ref = passphrase.as_ref().map(|passphrase| passphrase.as_str());
    let history = match history_storage.load(passphrase_ref) {
        Ok(loaded) => loaded.history,
        Err(StorageError::Io { source, .. })
            if create && source.kind() == std::io::ErrorKind::NotFound =>
        {
            History::default()
        }
        Err(error) if create && is_damaged(&error) => {
            set_aside(history_storage.path(), &error)?;
            History::default()
        }
        Err(error) => return Err(error.into()),
    };
    let pins = match pin_storage.load(passphrase_ref) {
        Ok(loaded) => loaded.pins,
        Err(StorageError::Io { source, .. })
            if create && source.kind() == std::io::ErrorKind::NotFound =>
        {
            PinStore::default()
        }
        Err(error) if create && is_damaged(&error) => {
            set_aside(pin_storage.path(), &error)?;
            PinStore::default()
        }
        Err(error) => return Err(error.into()),
    };
    let mut workspace = Workspace {
        history,
        pins,
        history_storage: Storage::new(history_storage.path()),
        pin_storage: PinStorage::new(pin_storage.path()),
        passphrase,
    };
    if workspace.history.apply_retention(unix_time_ms()?) > 0 {
        workspace.save_history()?;
    }
    Ok(workspace)
}

fn is_damaged(error: &StorageError) -> bool {
    matches!(
        error,
        StorageError::Json(_) | StorageError::History(_) | StorageError::Pins(_)
    )
}

/// One damaged file must not keep the popup from ever opening again. The file
/// stays next to the new one.
fn set_aside(path: &std::path::Path, error: &StorageError) -> Result<(), Box<dyn Error>> {
    let aside = path.with_extension(format!("damaged-{}.json", unix_time_ms()?));
    std::fs::rename(path, &aside)?;
    eprintln!(
        "{} is damaged ({error}) and is now {}",
        path.display(),
        aside.display()
    );
    Ok(())
}

fn pins_file(cli: &Cli) -> PathBuf {
    if let Some(path) = &cli.pins_file {
        return path.clone();
    }
    if std::env::var_os("CLIPBOARD_PINS_FILE").is_some() {
        default_pins_path()
    } else {
        cli.file.with_file_name("pins.json")
    }
}

fn category_id(pins: &PinStore, name: &str) -> Result<u64, Box<dyn Error>> {
    pins.categories()
        .iter()
        .find(|category| category.name.to_lowercase() == name.to_lowercase())
        .map(|category| category.id)
        .ok_or_else(|| invalid_input(format!("category {name} does not exist")).into())
}

fn read_stdin() -> Result<String, Box<dyn Error>> {
    let mut text = Zeroizing::new(String::new());
    let bytes_read = std::io::stdin()
        .lock()
        .take(MAX_INPUT_BYTES as u64 + 1)
        .read_to_string(&mut text)?;
    if bytes_read > MAX_INPUT_BYTES {
        return Err(invalid_input("clipboard input exceeds 16 MiB").into());
    }
    Ok(std::mem::take(&mut *text))
}

fn prompt_passphrase(prompt: &str) -> Result<String, Box<dyn Error>> {
    let mut passphrase = Zeroizing::new(rpassword::prompt_password(prompt)?);
    Ok(std::mem::take(&mut *passphrase))
}

fn new_passphrase() -> Result<String, Box<dyn Error>> {
    let mut passphrase = Zeroizing::new(rpassword::prompt_password(
        "New passphrase (12+ characters): ",
    )?);
    let confirmation = Zeroizing::new(rpassword::prompt_password("Confirm passphrase: ")?);
    let valid_length = (12..=1024).contains(&passphrase.chars().count());
    let matches = passphrase.as_str() == confirmation.as_str();
    if !valid_length {
        return Err(invalid_input("passphrase must contain 12 to 1024 characters").into());
    }
    if !matches {
        return Err(invalid_input("passphrases do not match").into());
    }
    Ok(std::mem::take(&mut *passphrase))
}

fn unix_time_ms() -> Result<u64, Box<dyn Error>> {
    Ok(u64::try_from(
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis(),
    )?)
}

fn invalid_input(message: impl Into<String>) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidInput, message.into())
}

#[cfg(windows)]
fn popup(workspace: Workspace, show: bool) -> Result<(), Box<dyn Error>> {
    clipboard_history::run_popup(
        clipboard_history::PopupStores {
            history: workspace.history,
            pins: workspace.pins,
            history_storage: workspace.history_storage,
            pin_storage: workspace.pin_storage,
            passphrase: workspace.passphrase,
        },
        show,
    )
    .inspect_err(|error| {
        design_tokens::ui::win32::show_no_window("Clipboard", &error.to_string())
    })?;
    Ok(())
}

#[cfg(not(windows))]
fn popup(_workspace: Workspace, _show: bool) -> Result<(), Box<dyn Error>> {
    Err(invalid_input("the popup is supported only on Windows").into())
}
