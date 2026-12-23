//! Looks for the games on this PC. It only reads: the registry, and the files
//! that the launchers keep. A launcher that is not there has no games.
#![allow(unsafe_code)]

use crate::launchers::{self, Installed};
use crate::{join, Cover, Game};
use design_tokens::ui::win32::wide;
use std::collections::HashMap;
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Security::Cryptography as crypto;
use windows_sys::Win32::System::Registry as reg;

const HKLM: reg::HKEY = reg::HKEY_LOCAL_MACHINE;
const HKCU: reg::HKEY = reg::HKEY_CURRENT_USER;
/// Most launchers are 32-bit programs, and Windows keeps those apart.
const SOFTWARE: [&str; 2] = [r"SOFTWARE\WOW6432Node", "SOFTWARE"];

/// Every game, Steam first.
pub fn games() -> Vec<Game> {
    let installed = installed();
    let mut games = steam();
    games.extend(epic());
    games.extend(xbox());
    games.extend(gog());
    games.extend(ubisoft(&installed));
    games.extend(ea());
    games.extend(riot());
    let known = |app| launchers::installed_game(app, &installed);
    games.extend(installed.iter().filter_map(known));
    // What was removed by hand is often still on the lists.
    games.retain(|game| game.folder.is_empty() || Path::new(&game.folder).is_dir());
    games
}

fn read(path: &str) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The names in a folder; none when there is no such folder.
fn files(folder: &str) -> Vec<String> {
    let list = std::fs::read_dir(folder).into_iter().flatten().flatten();
    list.map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect()
}

fn program_data(rest: &str) -> String {
    let folder = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
    join(&folder, rest)
}

fn steam() -> Vec<Game> {
    let Some(steam) = value(HKCU, r"Software\Valve\Steam", "SteamPath") else {
        return Vec::new();
    };
    let list = read(&join(&steam, r"steamapps\libraryfolders.vdf"));
    let mut libraries = launchers::steam_folders(&list.unwrap_or_default());
    if !libraries.iter().any(|one| same_folder(one, &steam)) {
        libraries.push(steam.clone());
    }
    let users: Vec<String> = files(&join(&steam, "userdata"))
        .iter()
        .map(|user| join(&steam, &format!(r"userdata\{user}\config")))
        .collect();
    let mut times: HashMap<u32, (u64, u64)> = HashMap::new();
    for user in &users {
        let text = read(&join(user, "localconfig.vdf")).unwrap_or_default();
        for (id, last, minutes) in launchers::steam_times(&text) {
            let own = times.entry(id).or_default();
            *own = (own.0.max(last), own.1.max(minutes));
        }
    }
    let mut games = Vec::new();
    for library in &libraries {
        let folder = join(library, "steamapps");
        for file in files(&folder) {
            if !file.starts_with("appmanifest_") || !file.ends_with(".acf") {
                continue;
            }
            let text = read(&join(&folder, &file)).unwrap_or_default();
            let Some(mut game) = launchers::steam_game(&text, library) else {
                continue;
            };
            let id = game.key["steam:".len()..].to_owned();
            if let Some((last, minutes)) = id.parse().ok().and_then(|id| times.get(&id)) {
                game.last_played = game.last_played.max((*last > 0).then_some(*last));
                game.minutes = Some(*minutes);
            }
            let own = users.iter().find_map(|user| {
                ["png", "jpg"]
                    .map(|end| join(user, &format!(r"grid\{id}p.{end}")))
                    .into_iter()
                    .find(|file| Path::new(file).is_file())
            });
            if let Some(cover) = own.or_else(|| steam_picture(&steam, &id, false)) {
                game.cover = Cover::Tall(cover);
            }
            game.wide = steam_picture(&steam, &id, true);
            games.push(game);
        }
    }
    games
}

/// Steam keeps pictures in `librarycache\620\`, for newer games one folder
/// deeper, and long ago as `librarycache\620_library_600x900.jpg`.
fn steam_picture(steam: &str, id: &str, wide: bool) -> Option<String> {
    let cache = join(steam, r"appcache\librarycache");
    let folder = join(&cache, id);
    let mut found: Vec<(usize, String)> = Vec::new();
    let mut look = |folder: &str, name: &str| {
        if let Some(rank) = launchers::steam_picture_rank(name, wide) {
            found.push((rank, join(folder, name)));
        }
    };
    for name in files(&folder) {
        look(&folder, &name);
        // A name without a dot is one of those deeper folders.
        if !name.contains('.') {
            let deeper = join(&folder, &name);
            for name in files(&deeper) {
                look(&deeper, &name);
            }
        }
    }
    let best = found.into_iter().min().map(|(_, file)| file);
    let old = if wide {
        "library_hero"
    } else {
        "library_600x900"
    };
    let old = join(&cache, &format!("{id}_{old}.jpg"));
    best.or_else(|| Path::new(&old).is_file().then_some(old))
}

fn epic() -> Vec<Game> {
    let folder = value(HKCU, r"Software\Epic Games\EOS", "ModSdkMetadataDir")
        .filter(|folder| Path::new(folder).is_dir())
        .unwrap_or_else(|| program_data(r"Epic\EpicGamesLauncher\Data\Manifests"));
    files(&folder)
        .iter()
        .filter(|file| file.ends_with(".item"))
        .filter_map(|file| launchers::epic_game(&read(&join(&folder, file))?))
        .collect()
}

/// The Epic launcher's list of everything this user owns, as JSON.
pub fn epic_catalog() -> Option<String> {
    let text = read(&program_data(
        r"Epic\EpicGamesLauncher\Data\Catalog\catcache.bin",
    ))?;
    String::from_utf8(launchers::from_base64(&text)?).ok()
}

fn xbox() -> Vec<Game> {
    let mut games = Vec::new();
    for letter in 'A'..='Z' {
        let Ok(root) = std::fs::read(format!(r"{letter}:\.GamingRoot")) else {
            continue;
        };
        for folder in launchers::gaming_root(&root) {
            let folder = join(&format!("{letter}:"), &folder);
            for game in files(&folder) {
                let content = join(&join(&folder, &game), "Content");
                let Some(manifest) = read(&join(&content, "appxmanifest.xml")) else {
                    continue;
                };
                let config = read(&join(&content, "MicrosoftGame.config")).unwrap_or_default();
                games.extend(launchers::xbox_game(
                    &manifest,
                    &config,
                    &content,
                    family_name,
                ));
            }
        }
    }
    games
}

fn family_name(package: &str, publisher: &str) -> Option<String> {
    let text: Vec<u8> = publisher
        .encode_utf16()
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    let mut hash = [0_u8; 32];
    let status = unsafe {
        crypto::BCryptHash(
            crypto::BCRYPT_SHA256_ALG_HANDLE,
            null(),
            0,
            text.as_ptr(),
            text.len() as u32,
            hash.as_mut_ptr(),
            hash.len() as u32,
        )
    };
    (status == 0).then(|| launchers::family_name(package, &hash))
}

fn gog() -> Vec<Game> {
    under("GOG.com\\Games", |path, id| {
        launchers::gog_game(id, |name| value(HKLM, path, name))
    })
}

fn ubisoft(installed: &[Installed]) -> Vec<Game> {
    under("Ubisoft\\Launcher\\Installs", |path, id| {
        let key = format!("Uplay Install {id}");
        let app = installed.iter().find(|app| app.key == key);
        let name = app.map(|app| app.name.clone());
        launchers::ubisoft_game(id, &value(HKLM, path, "InstallDir")?, name)
    })
}

fn ea() -> Vec<Game> {
    under("EA Games", |path, _| {
        let folder = value(HKLM, path, "Install Dir")?;
        let xml = read(&join(&folder, r"__Installer\installerdata.xml"))?;
        launchers::ea_game(&xml, &folder)
    })
}

fn riot() -> Vec<Game> {
    let installs = read(&program_data(r"Riot Games\RiotClientInstalls.json"));
    let Some(client) = installs.as_deref().and_then(launchers::riot_client) else {
        return Vec::new();
    };
    let folder = program_data(r"Riot Games\Metadata");
    files(&folder)
        .iter()
        .filter_map(|product| {
            let file = format!("{product}.product_settings.yaml");
            let text = read(&join(&join(&folder, product), &file))?;
            launchers::riot_game(&file, &text, &client)
        })
        .collect()
}

/// Asks about every key below `rest`, in both halves of the registry.
fn under(rest: &str, game: impl Fn(&str, &str) -> Option<Game>) -> Vec<Game> {
    let mut games: Vec<Game> = Vec::new();
    for software in SOFTWARE {
        let path = join(software, rest);
        for name in keys(HKLM, &path) {
            let found = game(&join(&path, &name), &name);
            games.extend(found.filter(|game| games.iter().all(|other| other.key != game.key)));
        }
    }
    games
}

/// Windows' own list of installed apps.
fn installed() -> Vec<Installed> {
    const LIST: &str = r"Microsoft\Windows\CurrentVersion\Uninstall";
    let mut apps = Vec::new();
    for (root, software) in [
        (HKLM, SOFTWARE[0]),
        (HKLM, SOFTWARE[1]),
        (HKCU, SOFTWARE[1]),
    ] {
        let path = join(software, LIST);
        // Amazon's keys have a slash in the name, so no `join` here.
        for key in keys(root, &path) {
            let text = |name| value(root, &format!("{path}\\{key}"), name).unwrap_or_default();
            apps.push(Installed {
                name: text("DisplayName"),
                folder: text("InstallLocation").trim_matches('"').to_owned(),
                remove: text("UninstallString"),
                key,
            });
        }
    }
    apps
}

fn same_folder(one: &str, other: &str) -> bool {
    join(one, "").eq_ignore_ascii_case(&join(other, ""))
}

fn keys(root: reg::HKEY, path: &str) -> Vec<String> {
    let mut names = Vec::new();
    unsafe {
        let mut key = null_mut();
        if reg::RegOpenKeyExW(root, wide(path).as_ptr(), 0, reg::KEY_READ, &mut key) != 0 {
            return names;
        }
        for index in 0.. {
            // A key's name has at most 255 letters.
            let (mut name, mut length) = ([0_u16; 256], 256);
            let code = reg::RegEnumKeyExW(
                key,
                index,
                name.as_mut_ptr(),
                &mut length,
                null(),
                null_mut(),
                null_mut(),
                null_mut(),
            );
            if code != 0 {
                break;
            }
            names.push(String::from_utf16_lossy(&name[..length as usize]));
        }
        reg::RegCloseKey(key);
    }
    names
}

fn value(root: reg::HKEY, path: &str, name: &str) -> Option<String> {
    text_value(root, path, name).filter(|text| !text.is_empty())
}

/// A text value of this user's own, or `None` when there is none.
pub fn users_value(path: &str, name: &str) -> Option<String> {
    text_value(HKCU, path, name)
}

fn text_value(root: reg::HKEY, path: &str, name: &str) -> Option<String> {
    let (path, name) = (wide(path), wide(name));
    let mut size = 0;
    let ask = |to: *mut u16, size: &mut u32| unsafe {
        // This also takes values with %names% in them, and fills those in.
        let how = reg::RRF_RT_REG_SZ;
        let (path, name) = (path.as_ptr(), name.as_ptr());
        reg::RegGetValueW(root, path, name, how, null_mut(), to.cast(), size) == 0
    };
    if !ask(null_mut(), &mut size) {
        return None;
    }
    let mut text = vec![0_u16; size as usize / 2 + 1];
    size = text.len() as u32 * 2;
    if !ask(text.as_mut_ptr(), &mut size) {
        return None;
    }
    let end = text.iter().position(|unit| *unit == 0).unwrap_or(0);
    Some(String::from_utf16_lossy(&text[..end]))
}

/// The largest program in a game's folder that is not a helper.
// shortcut: a guess, because Steam and Ubisoft do not write the program down
// where it can be read simply. The window names the file it found, so a wrong
// one shows. Read Steam's appinfo.vdf if it is often wrong.
pub fn main_program(folder: &str) -> Option<String> {
    let mut best: Option<(u64, String)> = None;
    let mut open = vec![(folder.to_owned(), 0)];
    let mut seen = 0;
    while let Some((folder, depth)) = open.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            seen += 1;
            if seen > 50_000 {
                break;
            }
            let (Ok(kind), name) = (entry.file_type(), entry.file_name()) else {
                continue;
            };
            let path = join(&folder, &name.to_string_lossy());
            if kind.is_dir() && depth < 5 {
                open.push((path, depth + 1));
            } else if kind.is_file() && launchers::can_be_the_game(&path) {
                let size = entry.metadata().map_or(0, |about| about.len());
                if best.as_ref().is_none_or(|(most, _)| size > *most) {
                    best = Some((size, path));
                }
            }
        }
    }
    best.map(|(_, path)| path)
}
