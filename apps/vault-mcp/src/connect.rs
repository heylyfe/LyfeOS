//! One-step client setup. `connect` prints ready-to-paste config, and
//! `connect claude` / `connect vibe` add the server to those clients' user
//! config files. Every change keeps a backup next to the file, touches only
//! the `lyfeos_vault` entry, and `disconnect` removes exactly that entry.

use serde_json::{json, Map, Value};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Name the server is registered under in every client.
pub const ENTRY: &str = "lyfeos_vault";

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Added { backup: Option<PathBuf> },
    Updated { backup: PathBuf },
    AlreadyConnected,
    Removed { backup: PathBuf },
    NotConnected,
}

/// The `mcpServers` JSON used by Claude Desktop, Cursor, LM Studio, Windsurf
/// and most other desktop MCP clients.
pub fn json_snippet(exe: &Path) -> String {
    let value =
        json!({ "mcpServers": { ENTRY: { "command": exe.to_string_lossy(), "args": [] } } });
    serde_json::to_string_pretty(&value).unwrap_or_default()
}

/// Mistral Vibe `config.toml` block.
pub fn vibe_snippet(exe: &Path) -> String {
    format!(
        "[[mcp_servers]]\nname = \"{ENTRY}\"\ntransport = \"stdio\"\ncommand = {}\nargs = []\nprompt = \"My notes vault: all my projects, ideas and plans\"\n",
        toml_string(&exe.to_string_lossy())
    )
}

/// A TOML literal string ('...') keeps Windows backslashes as they are.
fn toml_string(s: &str) -> String {
    if s.contains('\'') || s.contains('\n') {
        serde_json::to_string(s).unwrap_or_default()
    } else {
        format!("'{s}'")
    }
}

/// `%APPDATA%\Claude\claude_desktop_config.json` (macOS/Linux paths are
/// included so the code is testable anywhere).
pub fn claude_desktop_config() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("APPDATA").map(|d| {
            PathBuf::from(d)
                .join("Claude")
                .join("claude_desktop_config.json")
        })
    } else {
        std::env::var_os("HOME")
            .map(|h| PathBuf::from(h).join(".config/Claude/claude_desktop_config.json"))
    }
}

/// `%USERPROFILE%\.vibe\config.toml` (`VIBE_HOME` wins when set).
pub fn vibe_config() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("VIBE_HOME") {
        return Some(PathBuf::from(home).join("config.toml"));
    }
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(|h| PathBuf::from(h).join(".vibe").join("config.toml"))
}

pub fn add_json_client(config: &Path, exe: &Path) -> Result<Outcome, String> {
    let (mut root, existed) = read_json(config)?;
    let servers = root
        .entry("mcpServers")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or("mcpServers in that file is not an object; left unchanged")?;
    let entry = json!({ "command": exe.to_string_lossy(), "args": [] });
    let had = servers.get(ENTRY).cloned();
    if had.as_ref() == Some(&entry) {
        return Ok(Outcome::AlreadyConnected);
    }
    servers.insert(ENTRY.into(), entry);
    let backup = if existed { Some(backup(config)?) } else { None };
    write_atomic(
        config,
        &(serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_default() + "\n"),
    )?;
    Ok(match (had, backup) {
        (Some(_), Some(backup)) => Outcome::Updated { backup },
        (_, backup) => Outcome::Added { backup },
    })
}

pub fn remove_json_client(config: &Path) -> Result<Outcome, String> {
    if !config.exists() {
        return Ok(Outcome::NotConnected);
    }
    let (mut root, _) = read_json(config)?;
    let removed = root
        .get_mut("mcpServers")
        .and_then(Value::as_object_mut)
        .and_then(|s| s.remove(ENTRY));
    if removed.is_none() {
        return Ok(Outcome::NotConnected);
    }
    let backup = backup(config)?;
    write_atomic(
        config,
        &(serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_default() + "\n"),
    )?;
    Ok(Outcome::Removed { backup })
}

const VIBE_BEGIN: &str = "# >>> lyfeos_vault (added by lyfeos-vault-mcp connect)";
const VIBE_END: &str = "# <<< lyfeos_vault";

pub fn add_vibe(config: &Path, exe: &Path) -> Result<Outcome, String> {
    let existing = read_text(config)?;
    let block = format!("{VIBE_BEGIN}\n{}{VIBE_END}\n", vibe_snippet(exe));
    if let Some(current) = &existing {
        if current.contains(&block) {
            return Ok(Outcome::AlreadyConnected);
        }
        if current.contains(&format!("name = \"{ENTRY}\"")) && !current.contains(VIBE_BEGIN) {
            return Err(format!(
                "{} already has a hand-written {ENTRY} entry; left unchanged",
                config.display()
            ));
        }
    }
    let base = existing
        .as_deref()
        .map(strip_vibe_block)
        .unwrap_or_default();
    let mut text = base.trim_end().to_string();
    if !text.is_empty() {
        text.push_str("\n\n");
    }
    text.push_str(&block);
    let backup = match existing {
        Some(_) => Some(backup(config)?),
        None => None,
    };
    write_atomic(config, &text)?;
    Ok(Outcome::Added { backup })
}

pub fn remove_vibe(config: &Path) -> Result<Outcome, String> {
    let Some(current) = read_text(config)? else {
        return Ok(Outcome::NotConnected);
    };
    if !current.contains(VIBE_BEGIN) {
        return Ok(Outcome::NotConnected);
    }
    let backup = backup(config)?;
    let mut text = strip_vibe_block(&current).trim_end().to_string();
    text.push('\n');
    write_atomic(config, &text)?;
    Ok(Outcome::Removed { backup })
}

fn strip_vibe_block(text: &str) -> String {
    match (text.find(VIBE_BEGIN), text.find(VIBE_END)) {
        (Some(start), Some(end)) if end > start => {
            let after = &text[end + VIBE_END.len()..];
            format!(
                "{}{}",
                &text[..start],
                after.strip_prefix('\n').unwrap_or(after)
            )
        }
        _ => text.to_string(),
    }
}

fn read_text(path: &Path) -> Result<Option<String>, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("could not read {}: {e}", path.display())),
    }
}

fn read_json(path: &Path) -> Result<(Map<String, Value>, bool), String> {
    match read_text(path)? {
        None => Ok((Map::new(), false)),
        Some(text) if text.trim().is_empty() => Ok((Map::new(), true)),
        Some(text) => match serde_json::from_str::<Value>(&text) {
            Ok(Value::Object(map)) => Ok((map, true)),
            _ => Err(format!(
                "{} is not valid JSON; left unchanged. Paste the snippet by hand instead.",
                path.display()
            )),
        },
    }
}

/// Copy `file` to `file.lyfeos-backup[-N]`, never replacing an older backup.
fn backup(file: &Path) -> Result<PathBuf, String> {
    let bytes = fs::read(file).map_err(|e| format!("could not back up {}: {e}", file.display()))?;
    for n in 1..1000 {
        let mut name = file.as_os_str().to_owned();
        name.push(if n == 1 {
            ".lyfeos-backup".to_string()
        } else {
            format!(".lyfeos-backup-{n}")
        });
        let candidate = PathBuf::from(name);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(mut f) => {
                f.write_all(&bytes).map_err(|e| e.to_string())?;
                return Ok(candidate);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("could not back up {}: {e}", file.display())),
        }
    }
    Err("too many backups; delete old .lyfeos-backup files".into())
}

fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".lyfeos-tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, text).map_err(|e| format!("could not write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("could not replace {}: {e}", path.display()))
}
