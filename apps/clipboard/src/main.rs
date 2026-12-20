use clap::{Parser, Subcommand};
use clipboard_history::{
    default_history_path, platform_clipboard, CaptureOutcome, History, Storage, StorageError,
};
use std::error::Error;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};
use zeroize::{Zeroize, Zeroizing};

const MAX_INPUT_BYTES: usize = 16 * 1024 * 1024;

#[derive(Parser)]
#[command(name = "clipboard", version, about = "Local-only clipboard history")]
struct Cli {
    #[arg(long, global = true, default_value_os_t = default_history_path())]
    file: PathBuf,
    #[command(subcommand)]
    command: Command,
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
    },
    List,
    Show {
        id: u64,
    },
    Copy {
        id: u64,
    },
    Clear,
    ExcludeApp {
        name: String,
    },
    AllowApp {
        name: String,
    },
    Exclusions,
    Encrypt,
}

struct Session {
    history: History,
    passphrase: Option<String>,
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(passphrase) = &mut self.passphrase {
            passphrase.zeroize();
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let cli = Cli::parse();
    let storage = Storage::new(&cli.file);
    match cli.command {
        Command::Capture {
            app,
            stdin,
            encrypt,
        } => {
            capture(&storage, app, stdin, encrypt)?;
        }
        Command::List => {
            let session = load_session(&storage, false, false)?;
            println!("{:<8} {:<20} {:<12} SOURCE", "ID", "CAPTURED_MS", "BYTES");
            for entry in session.history.entries() {
                println!(
                    "{:<8} {:<20} {:<12} {}",
                    entry.id,
                    entry.captured_at_unix_ms,
                    entry.len(),
                    entry.source_app.as_deref().unwrap_or("-")
                );
            }
        }
        Command::Show { id } => {
            let session = load_session(&storage, false, false)?;
            let entry = find_entry(&session.history, id)?;
            let mut stdout = std::io::stdout().lock();
            stdout.write_all(entry.text.as_bytes())?;
            stdout.write_all(b"\n")?;
        }
        Command::Copy { id } => {
            let session = load_session(&storage, false, false)?;
            let entry = find_entry(&session.history, id)?;
            platform_clipboard().write_text(&entry.text)?;
            println!("copied entry {id}");
        }
        Command::Clear => {
            if storage.clear()? {
                println!("removed {}", storage.path().display());
            } else {
                println!("history is already clear");
            }
        }
        Command::ExcludeApp { name } => {
            let mut session = load_session(&storage, true, false)?;
            session.history.exclude_app(&name)?;
            save_session(&storage, &session)?;
            println!("excluded application {name}");
        }
        Command::AllowApp { name } => {
            let mut session = load_session(&storage, true, false)?;
            if session.history.allow_app(&name) {
                save_session(&storage, &session)?;
                println!("allowed application {name}");
            } else {
                println!("application {name} was not excluded");
            }
        }
        Command::Exclusions => {
            let session = load_session(&storage, true, false)?;
            for app in &session.history.config().excluded_apps {
                println!("{app}");
            }
        }
        Command::Encrypt => {
            let session = load_session(&storage, false, true)?;
            save_session(&storage, &session)?;
            println!("encrypted {}", storage.path().display());
        }
    }
    Ok(())
}

fn capture(
    storage: &Storage,
    app: Option<String>,
    use_stdin: bool,
    encrypt: bool,
) -> Result<(), Box<dyn Error>> {
    let (mut text, detected_app) = if use_stdin {
        let mut text = Zeroizing::new(String::new());
        let bytes_read = std::io::stdin()
            .lock()
            .take(MAX_INPUT_BYTES as u64 + 1)
            .read_to_string(&mut text)?;
        if bytes_read > MAX_INPUT_BYTES {
            return Err(invalid_input("clipboard input exceeds 16 MiB").into());
        }
        (text, None)
    } else {
        let snapshot = platform_clipboard()
            .read_text()?
            .ok_or_else(|| invalid_input("clipboard does not contain text"))?;
        (Zeroizing::new(snapshot.text), snapshot.source_app)
    };
    let mut session = load_session(storage, true, encrypt)?;
    let source_app = app.or(detected_app);
    let now = unix_time_ms()?;
    let outcome =
        session
            .history
            .capture(std::mem::take(&mut *text), source_app.as_deref(), now)?;
    match outcome {
        CaptureOutcome::Captured(id) => {
            save_session(storage, &session)?;
            println!("captured entry {id}");
        }
        CaptureOutcome::Duplicate(id) => {
            save_session(storage, &session)?;
            println!("duplicate of entry {id}");
        }
        CaptureOutcome::Excluded(reason) => {
            println!("excluded: {reason}");
        }
    }
    Ok(())
}

fn load_session(storage: &Storage, create: bool, encrypt: bool) -> Result<Session, Box<dyn Error>> {
    let session = if storage.is_encrypted()? {
        let mut passphrase = Zeroizing::new(rpassword::prompt_password("Passphrase: ")?);
        let loaded = storage.load(Some(&passphrase))?;
        Session {
            history: loaded.history,
            passphrase: Some(std::mem::take(&mut *passphrase)),
        }
    } else {
        match storage.load(None) {
            Ok(loaded) => {
                let passphrase = if encrypt {
                    Some(new_passphrase()?)
                } else {
                    None
                };
                Session {
                    history: loaded.history,
                    passphrase,
                }
            }
            Err(StorageError::Io { source, .. })
                if create && source.kind() == std::io::ErrorKind::NotFound =>
            {
                let passphrase = if encrypt {
                    Some(new_passphrase()?)
                } else {
                    None
                };
                Session {
                    history: History::default(),
                    passphrase,
                }
            }
            Err(error) => return Err(error.into()),
        }
    };
    prune_session(storage, session)
}

fn prune_session(storage: &Storage, mut session: Session) -> Result<Session, Box<dyn Error>> {
    if session.history.apply_retention(unix_time_ms()?) > 0 {
        save_session(storage, &session)?;
    }
    Ok(session)
}

fn save_session(storage: &Storage, session: &Session) -> Result<(), StorageError> {
    storage.save(&session.history, session.passphrase.as_deref())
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

fn find_entry(
    history: &History,
    id: u64,
) -> Result<&clipboard_history::ClipboardEntry, Box<dyn Error>> {
    history
        .entries()
        .iter()
        .find(|entry| entry.id == id)
        .ok_or_else(|| invalid_input(format!("history entry {id} does not exist")).into())
}

fn unix_time_ms() -> Result<u64, Box<dyn Error>> {
    Ok(u64::try_from(
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis(),
    )?)
}

fn invalid_input(message: impl Into<String>) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidInput, message.into())
}
