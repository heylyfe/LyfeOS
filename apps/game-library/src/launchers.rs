//! What each launcher writes about its games, turned into a [`Game`]. Nothing
//! here opens a file or asks Windows.

use crate::{file_name, join, parent, vdf, Cover, Game, Source, Start};
use serde::Deserialize;

/// The folders with games in `libraryfolders.vdf`.
pub fn steam_folders(text: &str) -> Vec<String> {
    let Some(file) = vdf::read(text) else {
        return Vec::new();
    };
    let Some(list) = file.map("libraryfolders") else {
        return Vec::new();
    };
    // Before 2021 the folder stood there by itself, beside other values.
    list.iter()
        .filter(|(name, _)| name.parse::<u32>().is_ok())
        .filter_map(|(_, node)| match node {
            vdf::Node::Map(map) => map.text("path"),
            vdf::Node::Text(path) => Some(path.as_str()),
        })
        .map(str::to_owned)
        .collect()
}

/// One `appmanifest_*.acf`. `None` for tools and for what is not installed.
pub fn steam_game(text: &str, library: &str) -> Option<Game> {
    let file = vdf::read(text)?;
    let app = file.map("AppState")?;
    let id: u32 = app.text("appid")?.parse().ok()?;
    let name = app.text("name")?;
    let flags: u32 = app.text("StateFlags")?.parse().ok()?;
    let is_tool = id == 228_980
        || name.starts_with("Proton ")
        || name.starts_with("Steam Linux Runtime")
        || name.starts_with("Steamworks ");
    // 4 is "fully installed"; it stays set while an update waits.
    if flags & 4 == 0 || is_tool {
        return None;
    }
    let folder = join(library, &join(r"steamapps\common", app.text("installdir")?));
    let played = app.text("LastPlayed").and_then(|time| time.parse().ok());
    Some(Game {
        key: format!("steam:{id}"),
        name: clean(name),
        source: Source::Steam,
        folder,
        exe: None,
        start: Start::Address(format!("steam://rungameid/{id}")),
        cover: Cover::None,
        wide: None,
        last_played: played.filter(|time| *time > 0),
        minutes: None,
    })
}

/// When each Steam game was last played and for how many minutes in all, from
/// one user's `localconfig.vdf`.
pub fn steam_times(text: &str) -> Vec<(u32, u64, u64)> {
    let file = vdf::read(text);
    let apps = file.as_ref().and_then(|file| {
        ["UserLocalConfigStore", "Software", "Valve", "Steam", "apps"]
            .iter()
            .try_fold(file, |map, name| map.map(name))
    });
    let Some(apps) = apps else {
        return Vec::new();
    };
    let number = |map: &vdf::Map, name: &str| {
        let text = map.text(name);
        text.and_then(|text| text.parse().ok()).unwrap_or(0)
    };
    apps.iter()
        .filter_map(|(id, node)| match node {
            vdf::Node::Map(map) => {
                let id = id.parse().ok()?;
                Some((id, number(map, "LastPlayed"), number(map, "Playtime")))
            }
            vdf::Node::Text(_) => None,
        })
        .collect()
}

/// How good a file in Steam's picture folder is as a tall cover, or as the wide
/// picture; 0 is best.
pub fn steam_picture_rank(file: &str, wide: bool) -> Option<usize> {
    let file = file.to_lowercase();
    let (stem, ending) = file.rsplit_once('.')?;
    if !["jpg", "png"].contains(&ending) {
        return None;
    }
    // Steam adds the language when the picture has words in it.
    let names: &[&str] = if wide {
        &["library_hero"]
    } else {
        &["library_600x900", "library_capsule"]
    };
    names.iter().position(|name| {
        stem == *name
            || stem
                .strip_prefix(name)
                .is_some_and(|rest| rest.starts_with('_') && !rest.starts_with("_blur"))
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct EpicItem {
    display_name: String,
    app_name: String,
    #[serde(default)]
    main_game_app_name: String,
    #[serde(default)]
    catalog_namespace: String,
    #[serde(default)]
    catalog_item_id: String,
    install_location: String,
    #[serde(default)]
    launch_executable: String,
    #[serde(default)]
    app_categories: Vec<String>,
    #[serde(default, rename = "bIsIncompleteInstall")]
    incomplete: bool,
}

/// One `.item` file of the Epic Games Launcher.
pub fn epic_game(text: &str) -> Option<Game> {
    let item: EpicItem = serde_json::from_str(text).ok()?;
    let extra = !item.main_game_app_name.is_empty() && item.main_game_app_name != item.app_name;
    let is_game =
        item.app_categories.is_empty() || item.app_categories.iter().any(|c| c == "games");
    if item.incomplete || extra || !is_game || item.app_name.is_empty() {
        return None;
    }
    let ids = [
        &item.catalog_namespace,
        &item.catalog_item_id,
        &item.app_name,
    ];
    // The full address says which game it is when two share a name.
    let app = if ids.iter().all(|id| !id.is_empty()) {
        ids.map(|id| escape(id)).join("%3A")
    } else {
        escape(&item.app_name)
    };
    let exe = &item.launch_executable;
    Some(Game {
        key: format!("epic:{}", item.app_name),
        name: clean(&item.display_name),
        source: Source::Epic,
        exe: (!exe.is_empty()).then(|| join(&item.install_location, exe)),
        folder: item.install_location,
        start: Start::Address(format!(
            "com.epicgames.launcher://apps/{app}?action=launch&silent=true"
        )),
        cover: Cover::None,
        wide: None,
        last_played: None,
        minutes: None,
    })
}

/// The folders named in a drive's `.GamingRoot`, without the drive.
pub fn gaming_root(bytes: &[u8]) -> Vec<String> {
    let Some(rest) = bytes.strip_prefix(b"RGBX") else {
        return Vec::new();
    };
    // Four bytes with the count, then UTF-16 with a zero after each folder.
    let units: Vec<u16> = rest
        .get(4..)
        .unwrap_or_default()
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    units
        .split(|unit| *unit == 0)
        .filter(|part| !part.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

/// An Xbox game, from its `appxmanifest.xml` and `MicrosoftGame.config`.
/// `family` turns a package's name and publisher into its family name.
pub fn xbox_game(
    manifest: &str,
    config: &str,
    folder: &str,
    family: impl Fn(&str, &str) -> Option<String>,
) -> Option<Game> {
    let identity = tag(manifest, "Identity")?;
    let package = attribute(identity, "Name")?;
    let family = family(&package, &attribute(identity, "Publisher")?)?;
    let app = attribute(tag(manifest, "Application")?, "Id")?;
    let visuals = tag(config, "ShellVisuals").unwrap_or_default();
    // A name that starts with ms-resource: is only a pointer to the real one.
    let real = |name: &String| !name.is_empty() && !name.starts_with("ms-resource:");
    let name = attribute(visuals, "DefaultDisplayName")
        .filter(real)
        .or_else(|| element(manifest, "DisplayName").filter(real));
    let name = name.unwrap_or_else(|| {
        let folder = folder.trim_end_matches(['\\', '/']);
        let own = file_name(folder);
        let own = if own.eq_ignore_ascii_case("content") {
            file_name(parent(folder))
        } else {
            own
        };
        own.to_owned()
    });
    let picture = attribute(visuals, "Square480x480Logo")
        .or_else(|| attribute(visuals, "Square150x150Logo"))
        .filter(|picture| !picture.is_empty());
    let exe = tag(config, "Executable").and_then(|tag| attribute(tag, "Name"));
    Some(Game {
        key: format!("xbox:{package}"),
        name: clean(&name),
        source: Source::Xbox,
        folder: folder.to_owned(),
        exe: exe.map(|exe| join(folder, &exe)),
        start: Start::Address(format!("shell:AppsFolder\\{family}!{app}")),
        cover: picture.map_or(Cover::None, |file| Cover::Square(join(folder, &file))),
        wide: attribute(visuals, "SplashScreenImage")
            .filter(|picture| !picture.is_empty())
            .map(|file| join(folder, &file)),
        last_played: None,
        minutes: None,
    })
}

/// A package's family name from the hash of its publisher (SHA-256 of the
/// UTF-16 text): the first eight bytes in Microsoft's alphabet of 32.
pub fn family_name(package: &str, hash: &[u8; 32]) -> String {
    const LETTERS: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
    let mut start = [0; 8];
    start.copy_from_slice(&hash[..8]);
    // 64 bits and one zero make thirteen groups of five.
    let bits = u128::from(u64::from_be_bytes(start)) << 1;
    let id: String = (0..13)
        .rev()
        .map(|group| char::from(LETTERS[(bits >> (group * 5)) as usize & 31]))
        .collect();
    format!("{package}_{id}")
}

/// A game that GOG has in the registry. Extras name the game they belong to.
pub fn gog_game(id: &str, value: impl Fn(&str) -> Option<String>) -> Option<Game> {
    let is_extra = value("dependsOn").is_some_and(|main| !main.is_empty());
    let exe = value("exe").filter(|exe| !exe.is_empty())?;
    if is_extra {
        return None;
    }
    let folder = value("path")?;
    Some(Game {
        key: format!("gog:{id}"),
        name: clean(&value("gameName")?),
        source: Source::Gog,
        start: Start::Program {
            arguments: value("launchParam").unwrap_or_default(),
            folder: value("workingDir")
                .filter(|folder| !folder.is_empty())
                .unwrap_or_else(|| parent(&exe).to_owned()),
            exe: exe.clone(),
        },
        exe: Some(exe),
        folder,
        cover: Cover::None,
        wide: None,
        last_played: None,
        minutes: None,
    })
}

/// An EA game, from the `installerdata.xml` in its folder. Its own program asks
/// the EA app for what it needs, as EA's desktop shortcuts do.
pub fn ea_game(xml: &str, folder: &str) -> Option<Game> {
    let title = elements(xml, "gameTitle")
        .find(|(tag, _)| attribute(tag, "locale").is_none_or(|locale| locale == "en_US"))
        .or_else(|| elements(xml, "gameTitle").next());
    let name = title.map_or_else(|| file_name(folder).to_owned(), |(_, title)| title);
    // Trials have a launcher of their own.
    let launcher = elements(xml, "launcher")
        .find(|(_, inside)| element(inside, "trial").as_deref() != Some("1"))?;
    let path = element(&launcher.1, "filePath")?;
    // `[HKEY_LOCAL_MACHINE\...\Install Dir]game.exe`: the brackets are the folder.
    let exe = join(folder, path.rsplit(']').next().unwrap_or(&path));
    let id = element(xml, "contentID").unwrap_or_else(|| name.clone());
    Some(Game {
        key: format!("ea:{id}"),
        name: clean(&name),
        source: Source::Ea,
        folder: folder.to_owned(),
        start: Start::Program {
            exe: exe.clone(),
            arguments: element(&launcher.1, "parameters").unwrap_or_default(),
            folder: parent(&exe).to_owned(),
        },
        exe: Some(exe),
        cover: Cover::None,
        wide: None,
        last_played: None,
        minutes: None,
    })
}

pub fn ubisoft_game(id: &str, folder: &str, name: Option<String>) -> Option<Game> {
    let id: u32 = id.parse().ok()?;
    let name = name.unwrap_or_else(|| file_name(folder).to_owned());
    Some(Game {
        key: format!("ubisoft:{id}"),
        name: clean(&name),
        source: Source::Ubisoft,
        folder: folder.to_owned(),
        exe: None,
        start: Start::Address(format!("uplay://launch/{id}/0")),
        cover: Cover::None,
        wide: None,
        last_played: None,
        minutes: None,
    })
}

/// A Riot game, from the name and text of its `.product_settings.yaml`.
pub fn riot_game(file: &str, text: &str, client: &str) -> Option<Game> {
    let product = file.strip_suffix(".product_settings.yaml")?;
    let (product, line) = product.split_once('.')?;
    let plain = |word: &str| {
        let ok = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
        !word.is_empty() && word.chars().all(ok)
    };
    if !plain(product) || !plain(line) {
        return None;
    }
    let folder = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("product_install_full_path:"))?;
    let folder = folder.trim().trim_matches(['"', '\'']).replace('/', "\\");
    let name = match product {
        "valorant" => "VALORANT",
        "league_of_legends" => "League of Legends",
        "bacon" => "Legends of Runeterra",
        "lion" => "2XKO",
        _ => return None,
    };
    // Test servers are games of their own.
    let name = match line {
        "live" => name.to_owned(),
        line => format!("{name} ({line})"),
    };
    Some(Game {
        key: format!("riot:{product}.{line}"),
        name,
        source: Source::Riot,
        folder,
        exe: None,
        start: Start::Program {
            exe: client.replace('/', "\\"),
            arguments: format!("--launch-product={product} --launch-patchline={line}"),
            folder: String::new(),
        },
        cover: Cover::None,
        wide: None,
        last_played: None,
        minutes: None,
    })
}

/// Where Riot's own client is, from `RiotClientInstalls.json`.
pub fn riot_client(text: &str) -> Option<String> {
    let file: serde_json::Value = serde_json::from_str(text).ok()?;
    ["rc_live", "rc_default"]
        .iter()
        .find_map(|name| file.get(name)?.as_str())
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
}

/// Battle.net's names for a game when it is removed, and when it is started.
const BATTLE_NET: &[(&str, &str)] = &[
    ("wow", "WoW"),
    ("wow_classic", "WoW_wow_classic"),
    ("diablo3", "D3"),
    ("fen", "Fen"),
    ("osi", "OSI"),
    ("anbs", "ANBS"),
    ("d1", "D1"),
    ("s1", "S1"),
    ("s2", "S2"),
    ("hs_beta", "WTCG"),
    ("heroes", "Hero"),
    ("prometheus", "Pro"),
    ("w1", "W1"),
    ("w1r", "W1R"),
    ("w2", "W2"),
    ("w2r", "W2R"),
    ("w3", "W3"),
    ("gryphon", "GRY"),
    ("rtro", "RTRO"),
    ("wlby", "WLBY"),
    ("viper", "VIPR"),
    ("odin", "ODIN"),
    ("lazarus", "LAZR"),
    ("zeus", "ZEUS"),
    ("fore", "FORE"),
    ("auks", "AUKS"),
    ("pinta", "PNTA"),
    ("aris", "ARIS"),
    ("scorpio", "SCOR"),
    ("arkansas", "ARK"),
    ("libra", "LBRA"),
    ("aqua", "AQUA"),
];

/// One program in Windows' list of installed apps.
#[derive(Clone, Debug, Default)]
pub struct Installed {
    pub key: String,
    pub name: String,
    pub folder: String,
    pub remove: String,
}

/// Battle.net, Rockstar and Amazon games are known by how they are removed.
pub fn installed_game(app: &Installed, all: &[Installed]) -> Option<Game> {
    let game = |source: Source, id: &str, start: Start| Game {
        key: format!("{}:{id}", source.name().to_lowercase()),
        name: clean(&app.name),
        source,
        folder: app.folder.clone(),
        exe: None,
        start,
        cover: Cover::None,
        wide: None,
        last_played: None,
        minutes: None,
    };
    let after = |mark: &str| {
        let lower = app.remove.to_lowercase();
        let start = lower.find(mark)? + mark.len();
        let word = app.remove.get(start..)?.split_whitespace().next()?;
        let word = word.trim_matches('"');
        let plain = |letter: char| letter.is_ascii_alphanumeric() || "_-".contains(letter);
        (!word.is_empty() && word.chars().all(plain)).then(|| word.to_owned())
    };
    if app.name.is_empty() || app.folder.is_empty() {
        return None;
    }
    let remove = app.remove.to_lowercase();
    if remove.contains("battle.net") {
        let id = after("--uid=")?;
        if ["battle.net", "agent", "bna"].contains(&id.to_lowercase().as_str()) {
            return None;
        }
        let own = all.iter().find(|other| other.name == "Battle.net")?;
        let code = BATTLE_NET
            .iter()
            .find(|(uid, _)| uid.eq_ignore_ascii_case(&id));
        let arguments = match code {
            Some((_, code)) => format!("--exec=\"launch {code}\""),
            // A game that is newer than this list: Battle.net shows its page.
            None => format!("--game={id}"),
        };
        let start = Start::Program {
            exe: join(&own.folder, "Battle.net.exe"),
            arguments,
            folder: own.folder.clone(),
        };
        return Some(game(Source::BattleNet, &id.to_lowercase(), start));
    }
    if remove.contains("rockstar games") {
        let id = after("-uninstall=")?;
        let exe = app.remove.trim_start_matches('"');
        let exe = &exe[..exe.to_lowercase().find(".exe")? + 4];
        if ["launcher", "rockstar-games-launcher"].contains(&id.to_lowercase().as_str()) {
            return None;
        }
        // A quote after a backslash would be part of the folder.
        let folder = app.folder.trim_end_matches('\\');
        let start = Start::Program {
            exe: exe.to_owned(),
            arguments: format!("-launchTitleInFolder \"{folder}\""),
            folder: parent(exe).to_owned(),
        };
        return Some(game(Source::Rockstar, &id, start));
    }
    if app.key.starts_with("AmazonGames/") {
        let id = after(" -p ")?;
        let start = Start::Address(format!("amazon-games://play/{id}"));
        return Some(game(Source::Amazon, &id, start));
    }
    None
}

/// Whether a program in a game's folder can be the game itself.
pub fn can_be_the_game(exe: &str) -> bool {
    const HELPERS: &[&str] = &[
        "crash",
        "unins",
        "setup",
        "install",
        "redist",
        "vc_",
        "dxwebsetup",
        "directx",
        "dotnet",
        "anticheat",
        "easyanti",
        "battleye",
        "beservice",
        "eac",
        "launcher",
        "helper",
        "report",
        "server",
        "cefprocess",
        "subprocess",
        "webhelper",
        "updater",
        "config",
        "benchmark",
        "touchup",
        "cleanup",
        "activation",
        "overlay",
        "editor",
        "7z",
    ];
    let name = file_name(exe).to_lowercase();
    name.ends_with(".exe") && !HELPERS.iter().any(|helper| name.contains(helper))
}

/// Names come with signs that nobody types.
fn clean(name: &str) -> String {
    let name = name.replace(['™', '®', '©'], "");
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn escape(id: &str) -> String {
    id.bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => {
                char::from(byte).to_string()
            }
            byte => format!("%{byte:02X}"),
        })
        .collect()
}

/// The first `<name ...>` in simple XML, brackets included.
// shortcut: no real XML reader. These files have no CDATA or odd prefixes; add
// one if a launcher ever writes them.
fn tag<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let mut from = 0;
    loop {
        let start = from + xml.get(from..)?.find(&format!("<{name}"))?;
        from = start + name.len() + 1;
        let next = xml[from..].chars().next()?;
        if next.is_whitespace() || next == '>' || next == '/' {
            let end = xml[from..].find('>')?;
            return Some(&xml[start..=from + end]);
        }
    }
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let mut from = 0;
    loop {
        let start = from + tag.get(from..)?.find(name)?;
        from = start + name.len();
        let alone = tag[..start].ends_with(char::is_whitespace);
        let Some(rest) = tag[from..].trim_start().strip_prefix('=') else {
            continue;
        };
        let rest = rest.trim_start();
        let quote = rest.chars().next()?;
        if alone && (quote == '"' || quote == '\'') {
            return Some(plain(rest[1..].split(quote).next()?));
        }
    }
}

/// Every `<name ...>inside</name>`, as the opening tag and what is inside.
fn elements<'a>(xml: &'a str, name: &'a str) -> impl Iterator<Item = (&'a str, String)> + 'a {
    let mut rest = xml;
    std::iter::from_fn(move || {
        let open = tag(rest, name)?;
        let start = open.as_ptr() as usize - rest.as_ptr() as usize + open.len();
        let end = start + rest[start..].find(&format!("</{name}>"))?;
        let inside = &rest[start..end];
        rest = &rest[end..];
        let words = if inside.contains('<') {
            inside.to_owned()
        } else {
            plain(inside.trim())
        };
        Some((open, words))
    })
}

fn element(xml: &str, name: &str) -> Option<String> {
    elements(xml, name).next().map(|(_, inside)| inside)
}

fn plain(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EpicEntry {
    #[serde(default)]
    release_info: Vec<EpicRelease>,
    #[serde(default)]
    key_images: Vec<EpicPicture>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EpicRelease {
    #[serde(default)]
    app_id: String,
}

#[derive(Deserialize)]
struct EpicPicture {
    #[serde(rename = "type")]
    kind: String,
    url: String,
}

/// The addresses of a game's tall and wide picture, from the Epic launcher's
/// `catcache.bin`. Only Epic's own servers count.
pub fn epic_pictures(catalog: &str, key: &str) -> (Option<String>, Option<String>) {
    let Some(app) = key.strip_prefix("epic:") else {
        return (None, None);
    };
    // One strange entry must not cost the others their pictures.
    let entries: Vec<serde_json::Value> = serde_json::from_str(catalog).unwrap_or_default();
    let entry = entries
        .into_iter()
        .filter_map(|entry| serde_json::from_value::<EpicEntry>(entry).ok())
        .find(|entry| entry.release_info.iter().any(|one| one.app_id == app));
    let find = |kind: &str| {
        let pictures = &entry.as_ref()?.key_images;
        let picture = pictures.iter().find(|picture| picture.kind == kind)?;
        is_epics(&picture.url).then(|| picture.url.clone())
    };
    (find("DieselGameBoxTall"), find("DieselGameBox"))
}

fn is_epics(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    [".epicgames.com", ".unrealengine.com"]
        .iter()
        .any(|end| host.ends_with(end))
        && host
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || ".-".contains(letter))
}

/// Base64, as the Epic launcher writes its catalogue.
pub fn from_base64(text: &str) -> Option<Vec<u8>> {
    let (mut bytes, mut bits, mut count) = (Vec::new(), 0_u32, 0);
    for letter in text.trim().trim_end_matches('=').bytes() {
        let value = match letter {
            b'A'..=b'Z' => letter - b'A',
            b'a'..=b'z' => letter - b'a' + 26,
            b'0'..=b'9' => letter - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = bits << 6 | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
        }
    }
    Some(bytes)
}
