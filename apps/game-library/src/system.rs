//! What Game Library asks Windows to do. Nothing here touches a game's own files or
//! its running program.
#![allow(unsafe_code)]

use crate::art::{self, Art};
use crate::find::users_value;
use crate::{graphics, Game, Start};
use design_tokens::ui::win32::wide;
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};
use windows_sys::Win32::System::Com::Urlmon::URLDownloadToFileW;
use windows_sys::Win32::System::Registry as reg;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const PREFERENCES: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";

/// Seconds since 1970.
pub fn now() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |time| time.as_secs())
}

/// Where Game Library keeps what the user changed.
pub fn saved_file() -> Result<PathBuf, String> {
    let folder = std::env::var_os("APPDATA").ok_or("APPDATA is not set")?;
    Ok(PathBuf::from(folder).join(r"LyfeOS\GameLibrary\games.json"))
}

/// Starts a game the way its launcher's own shortcut does.
pub fn start(start: &Start) -> Result<(), String> {
    let (file, arguments, folder) = match start {
        Start::Address(address) => (address, "", ""),
        Start::Program {
            exe,
            arguments,
            folder,
        } => {
            if !Path::new(exe).is_file() {
                return Err(format!("{exe} is not there any more"));
            }
            (exe, arguments.as_str(), folder.as_str())
        }
    };
    let (open, file, arguments) = (wide("open"), wide(file), wide(arguments));
    let folder = (!folder.is_empty()).then(|| wide(folder));
    let folder = folder.as_ref().map_or(null(), |folder| folder.as_ptr());
    let code = unsafe {
        ShellExecuteW(
            null_mut(),
            open.as_ptr(),
            file.as_ptr(),
            arguments.as_ptr(),
            folder,
            SW_SHOWNORMAL,
        )
    } as usize;
    match code {
        33.. => Ok(()),
        // SE_ERR_NOASSOC: nothing answers to this kind of address.
        31 => Err("Its launcher is not installed any more".into()),
        code => Err(format!("Windows could not start it (code {code})")),
    }
}

pub fn has_fast_card(exe: &str) -> bool {
    users_value(PREFERENCES, exe).is_some_and(|value| graphics::is_fast(&value))
}

/// For this user only. Off leaves the value as if it had never been there.
pub fn set_fast_card(exe: &str, fast: bool) -> Result<(), String> {
    let old = users_value(PREFERENCES, exe).unwrap_or_default();
    let (key, name) = (wide(PREFERENCES), wide(exe));
    let code = unsafe {
        match graphics::with_fast(&old, fast) {
            Some(value) => {
                let value = wide(&value);
                reg::RegSetKeyValueW(
                    reg::HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    reg::REG_SZ,
                    value.as_ptr().cast(),
                    value.len() as u32 * 2,
                )
            }
            None => reg::RegDeleteKeyValueW(reg::HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()),
        }
    };
    if has_fast_card(exe) == fast {
        return Ok(());
    }
    Err(std::io::Error::from_raw_os_error(code as i32).to_string())
}

/// What is known about a game's pictures on the internet.
#[derive(Default, Serialize, Deserialize)]
struct Known {
    art: Art,
    /// When it was asked, in seconds since 1970.
    asked: u64,
}

/// A game's pictures from its shop, as files on this PC.
#[derive(Clone, Debug, Default)]
pub struct Pictures {
    pub tall: Option<String>,
    pub square: Option<String>,
    pub wide: Option<String>,
}

fn picture_file(key: &str, end: &str) -> Option<PathBuf> {
    let folder =
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"LyfeOS\GameLibrary\covers");
    let plain = |letter: char| letter.is_ascii_alphanumeric() || "-.".contains(letter);
    let name = key.replace(|letter| !plain(letter), "_");
    Some(folder.join(format!("{name}{end}")))
}

/// What was found before. `None` when it is time to look.
pub fn kept_pictures(key: &str) -> Option<Pictures> {
    const WEEK: u64 = 7 * 86_400;
    let known: Known =
        serde_json::from_slice(&std::fs::read(picture_file(key, ".json")?).ok()?).ok()?;
    if known.art.tall.is_none() && now().saturating_sub(known.asked) > WEEK {
        return None;
    }
    // A picture that did not arrive the first time is tried again.
    let file = |url: &Option<String>, end: &str| match url {
        Some(_) => {
            let file = picture_file(key, end)?;
            file.is_file()
                .then(|| Some(file.to_string_lossy().into_owned()))
        }
        None => Some(None),
    };
    Some(Pictures {
        tall: file(&known.art.tall, "-tall.jpg")?,
        square: file(&known.art.square, "-square.jpg")?,
        wide: file(&known.art.wide, "-wide.jpg")?,
    })
}

/// Looks for a game's pictures and keeps them, so that they are asked for
/// only once. `epic` is the Epic launcher's own list.
pub fn find_pictures(game: &Game, epic: &str) -> Pictures {
    if let Some(kept) = kept_pictures(&game.key) {
        return kept;
    }
    let answered = Cell::new(false);
    let art = art::look_up(game, epic, |url| {
        let file = own_file(&std::env::temp_dir().join("game-library-answer"));
        let text = download(url, &file).and_then(|()| std::fs::read(&file).ok());
        let _ = std::fs::remove_file(&file);
        answered.set(answered.get() || text.is_some());
        Some(String::from_utf8_lossy(&text?).into_owned())
    });
    let get = |url: &Option<String>, end: &str| {
        let (url, file) = (url.as_ref()?, picture_file(&game.key, end)?);
        std::fs::create_dir_all(file.parent()?).ok()?;
        if !file.is_file() {
            let new = own_file(&file);
            download(url, &new)?;
            if !std::fs::read(&new).is_ok_and(|bytes| art::is_picture(&bytes)) {
                // Some servers answer with a page that says no.
                let _ = std::fs::remove_file(new);
                return None;
            }
            std::fs::rename(new, &file).ok()?;
        }
        Some(file.to_string_lossy().into_owned())
    };
    let pictures = Pictures {
        tall: get(&art.tall, "-tall.jpg"),
        square: get(&art.square, "-square.jpg"),
        wide: get(&art.wide, "-wide.jpg"),
    };
    // Without internet nothing was learned: the next start asks again.
    if answered.get() || art != Art::default() {
        let known = Known { art, asked: now() };
        let file = picture_file(&game.key, ".json");
        if let (Some(file), Ok(text)) = (file, serde_json::to_vec(&known)) {
            let folder = file.parent().map(std::fs::create_dir_all);
            let new = own_file(&file);
            if matches!(folder, Some(Ok(()))) && std::fs::write(&new, text).is_ok() {
                let _ = std::fs::rename(new, file);
            }
        }
    }
    pictures
}

/// A name beside `file` that no other thread or window uses.
fn own_file(file: &Path) -> PathBuf {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    file.with_extension(format!("{}-{count}.new", std::process::id()))
}

fn download(url: &str, to: &Path) -> Option<()> {
    let (address, to) = (wide(url), wide(&to.to_string_lossy()));
    let none = null_mut();
    let code = unsafe { URLDownloadToFileW(none, address.as_ptr(), to.as_ptr(), 0, none) };
    (code == 0).then_some(())
}
