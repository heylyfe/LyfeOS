use daily::app::{parse_command, Command, Config, Daily};
#[cfg(windows)]
use daily::frontend::Frontend;
use daily::time::system_now;
use notifications_core::settings::default_config;
#[cfg(not(windows))]
use notifications_core::{FakeBackend, FixedPresence, SystemPresence};
use notifications_core::{FixedActivity, Notifier, PolicyState};
use std::io::Read;
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("daily: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.is_empty() {
        return launch();
    }
    if args.len() == 1 && matches!(args[0].as_str(), "--help" | "-h" | "help") {
        for line in daily::app::help_lines() {
            println!("{line}");
        }
        println!("With no arguments on Windows, Daily opens its Win32 front-end.");
        println!("Data: %APPDATA%\\LyfeOS\\Daily; notes: Documents\\LyfeOS Notes\\Sticky Notes.");
        println!("Offline only. No currency rates, telemetry, autostart or admin features.");
        return Ok(());
    }
    let command = parse_command(&args.join(" ")).map_err(|error| error.to_string())?;
    #[cfg(not(windows))]
    if matches!(&command, Command::Tick) {
        return Err("tick needs the Windows notification backend; non-Windows tests inject fakes through the library API".into());
    }
    let note_text = if matches!(&command, Command::NoteSave { .. }) {
        eprintln!("Reading Markdown from stdin; finish with EOF. Empty input is refused.");
        let mut markdown = String::new();
        std::io::stdin()
            .read_to_string(&mut markdown)
            .map_err(|error| format!("failed to read Markdown: {error}"))?;
        if markdown.is_empty() {
            return Err("refusing to save a note from empty CLI input".into());
        }
        markdown
    } else {
        String::new()
    };
    let mut app = headless_app()?;
    let response = app
        .execute(command, &note_text, system_now())
        .map_err(|error| error.to_string())?;
    for line in response.lines {
        println!("{line}");
    }
    if let Some(note) = response.editor {
        print!("{}", note.markdown);
    }
    Ok(())
}

#[cfg(not(windows))]
fn headless_app() -> Result<Daily<FakeBackend>, String> {
    Daily::load(Config::for_user(), fake_notifier()).map_err(|error| error.to_string())
}

#[cfg(windows)]
fn headless_app() -> Result<Daily<notifications_core::windows::ToastBackend>, String> {
    Daily::load(Config::for_user(), toast_notifier()?).map_err(|error| error.to_string())
}

#[cfg(not(windows))]
fn fake_notifier() -> Notifier<FakeBackend> {
    Notifier::new(
        default_config(),
        FakeBackend::default(),
        Box::new(FixedActivity(PolicyState::Normal)),
        Box::new(FixedPresence(SystemPresence::Available)),
    )
}

#[cfg(windows)]
fn toast_notifier() -> Result<Notifier<notifications_core::windows::ToastBackend>, String> {
    let backend =
        notifications_core::windows::ToastBackend::new(notifications_core::windows::DEFAULT_AUMID)
            .map_err(|error| error.to_string())?;
    Ok(Notifier::new(
        default_config(),
        backend,
        Box::new(FixedActivity(PolicyState::Normal)),
        Box::new(notifications_core::windows::WindowsPresence),
    ))
}

#[cfg(windows)]
fn launch() -> Result<(), String> {
    let mut app = headless_app()?;
    let mut frontend = daily::windows::Win32Frontend::new();
    frontend.run(&mut app).map_err(|error| error.to_string())
}

#[cfg(not(windows))]
fn launch() -> Result<(), String> {
    for line in daily::app::help_lines() {
        println!("{line}");
    }
    println!(
        "The window front-end is Windows-only; this build provides the headless command core."
    );
    Ok(())
}
