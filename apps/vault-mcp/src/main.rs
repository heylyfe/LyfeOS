//! `lyfeos-vault-mcp`: local MCP server over the Notepad vault.
//!
//! With no command it serves MCP on stdin/stdout (this is what AI apps run).
//! Everything else is for the owner: `connect`, `disconnect`, `config`.

use notepad::fs::RealFs;
use notepad::vault::Vault;
use notepad::Config;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use vault_mcp::config::Settings;
use vault_mcp::connect::{self, Outcome};
use vault_mcp::{cache_dir_for, guard, Server};

const USAGE: &str = "\
lyfeos-vault-mcp — lets AI apps (Claude, Mistral, ...) read your LyfeOS notes vault

  lyfeos-vault-mcp connect            show your vault and copy-paste setup for any AI app
  lyfeos-vault-mcp connect claude     add it to Claude Desktop (keeps a backup)
  lyfeos-vault-mcp connect vibe       add it to Mistral Vibe (keeps a backup)
  lyfeos-vault-mcp disconnect claude|vibe
  lyfeos-vault-mcp config             show settings
  lyfeos-vault-mcp config writes on|off
  lyfeos-vault-mcp config vault <folder>|default
  lyfeos-vault-mcp config exclude add|remove <folder or note>
  lyfeos-vault-mcp [--vault <folder>] serve MCP on stdin/stdout (AI apps run this)

Read-only unless writes are on. Writes only create or append notes in Inbox/,
never overwrite. Local only: no network, no admin, nothing outside your user.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        None | Some("--vault") | Some("serve") => serve(&args),
        Some("connect") => connect_cmd(args.get(1).map(String::as_str), true),
        Some("disconnect") => connect_cmd(args.get(1).map(String::as_str), false),
        Some("config") => config_cmd(&args[1..]),
        Some("-h") | Some("--help") | Some("help") => {
            println!("{USAGE}");
            Ok(())
        }
        Some(other) => Err(format!("unknown command: {other}\n\n{USAGE}")),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("lyfeos-vault-mcp: {e}");
            ExitCode::FAILURE
        }
    }
}

fn open_vault(override_root: Option<PathBuf>) -> Result<(Server, PathBuf), String> {
    let mut settings = Settings::open(None)?;
    let values = settings.values()?;
    // A typo here would show notes the owner believes are hidden: do not start.
    if let Some(problem) = values
        .exclude
        .iter()
        .find_map(|entry| guard::exclude_problem(entry))
    {
        return Err(format!(
            "{problem}\nRemove it with: lyfeos-vault-mcp config exclude remove \"<entry>\""
        ));
    }
    let notepad = Config::for_user();
    let root = override_root.unwrap_or_else(|| values.vault_root(&notepad.default_vault));
    if !root.is_dir() {
        return Err(format!(
            "vault folder not found: {}\nSet it with: lyfeos-vault-mcp config vault \"<folder>\"",
            root.display()
        ));
    }
    let data_dir = notepad
        .data_dir
        .parent()
        .unwrap_or(&notepad.data_dir)
        .join("VaultMCP");
    let fs = Arc::new(RealFs::new());
    let vault = Vault::open(fs.clone(), &root, &cache_dir_for(&data_dir, &root))
        .map_err(|e| e.to_string())?;
    Ok((Server::new(vault, fs, values.policy()), root))
}

fn serve(args: &[String]) -> Result<(), String> {
    let root = args
        .iter()
        .position(|a| a == "--vault")
        .map(|i| {
            args.get(i + 1)
                .map(PathBuf::from)
                .ok_or("--vault needs a folder")
        })
        .transpose()?;
    let (mut server, root) = open_vault(root)?;
    eprintln!("lyfeos-vault-mcp: serving {}", root.display());
    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if let Some(reply) = server.handle_line(&line) {
            writeln!(stdout, "{reply}").map_err(|e| e.to_string())?;
            stdout.flush().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn connect_cmd(target: Option<&str>, add: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let outcome = match (target, add) {
        (None, true) => return print_setup(&exe),
        (Some("claude"), true) => connect::add_json_client(&claude_path()?, &exe),
        (Some("claude"), false) => connect::remove_json_client(&claude_path()?),
        (Some("vibe"), true) => connect::add_vibe(&vibe_path()?, &exe),
        (Some("vibe"), false) => connect::remove_vibe(&vibe_path()?),
        _ => return Err(format!("expected claude or vibe\n\n{USAGE}")),
    }?;
    let app = if target == Some("claude") {
        "Claude Desktop"
    } else {
        "Mistral Vibe"
    };
    match outcome {
        Outcome::Added { backup } => {
            println!("Connected. Restart {app} and ask it about your notes.");
            if let Some(b) = backup {
                println!("Backup of the old config: {}", b.display());
            }
        }
        Outcome::Updated { backup } => println!(
            "Updated the program path. Restart {app}.\nBackup: {}",
            backup.display()
        ),
        Outcome::AlreadyConnected => println!("Already connected to {app}."),
        Outcome::Removed { backup } => println!(
            "Disconnected from {app}. Restart it.\nBackup: {}",
            backup.display()
        ),
        Outcome::NotConnected => println!("{app} was not connected; nothing changed."),
    }
    Ok(())
}

fn claude_path() -> Result<PathBuf, String> {
    connect::claude_desktop_config().ok_or_else(|| "could not find %APPDATA%".into())
}

fn vibe_path() -> Result<PathBuf, String> {
    connect::vibe_config().ok_or_else(|| "could not find your user folder".into())
}

fn print_setup(exe: &std::path::Path) -> Result<(), String> {
    let (server, root) = open_vault(None)?;
    let mut settings = Settings::open(None)?;
    let values = settings.values()?;
    println!(
        "Vault:   {} ({} notes)",
        root.display(),
        server.vault().notes().len()
    );
    println!(
        "Writes:  {}",
        if values.writes_enabled {
            "ON (Inbox only, never overwrites)"
        } else {
            "off (read-only)"
        }
    );
    println!(
        "Hidden:  secret-looking notes, Private/ and Secrets/ folders{}",
        if values.exclude.is_empty() {
            String::new()
        } else {
            format!(", {}", values.exclude.join(", "))
        }
    );
    println!("\nEasiest: run one of these, then restart the app:");
    println!("  lyfeos-vault-mcp connect claude");
    println!("  lyfeos-vault-mcp connect vibe");
    println!("\nAny other MCP app (Cursor, LM Studio, ...): paste this into its MCP config:\n");
    println!("{}", connect::json_snippet(exe));
    println!("\nMistral Vibe by hand (add to ~/.vibe/config.toml):\n");
    print!("{}", connect::vibe_snippet(exe));
    Ok(())
}

fn config_cmd(args: &[String]) -> Result<(), String> {
    let mut settings = Settings::open(None)?;
    let arg = |i: usize| args.get(i).map(String::as_str);
    match (arg(0), arg(1)) {
        (None, _) => {}
        (Some("writes"), Some("on")) => settings.set_writes(true)?,
        (Some("writes"), Some("off")) => settings.set_writes(false)?,
        (Some("vault"), Some("default")) => settings.set_root("")?,
        (Some("vault"), Some(folder)) => settings.set_root(folder)?,
        (Some("exclude"), Some(op @ ("add" | "remove"))) => {
            let item = args
                .get(2)
                .ok_or("exclude needs a folder or note")?
                .trim()
                .to_string();
            let mut list = settings.values()?.exclude;
            list.retain(|x| !x.eq_ignore_ascii_case(&item));
            if op == "add" {
                if let Some(problem) = guard::exclude_problem(&item) {
                    return Err(problem);
                }
                list.push(item);
            }
            settings.set_exclude(list)?;
        }
        _ => return Err(format!("unknown config command\n\n{USAGE}")),
    }
    let values = settings.values()?;
    println!("Settings file: {}", settings.path().display());
    println!(
        "writes:  {}",
        if values.writes_enabled { "on" } else { "off" }
    );
    println!(
        "vault:   {}",
        if values.root.is_empty() {
            "default (Documents\\LyfeOS Notes)".into()
        } else {
            values.root.clone()
        }
    );
    println!(
        "exclude: {}",
        if values.exclude.is_empty() {
            "(none)".into()
        } else {
            values.exclude.join(", ")
        }
    );
    if arg(0).is_some() {
        println!("Restart your AI app so it picks up the change.");
    }
    Ok(())
}
