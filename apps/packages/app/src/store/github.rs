//! Projects on GitHub and the files they offer, from GitHub's open API. It
//! needs no account, and answers 10 searches a minute and 60 questions an hour.

use super::pictures::Album;
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Repo {
    /// `owner/name`.
    pub full: String,
    pub about: String,
    pub stars: u64,
    /// The address of its owner's picture.
    pub picture: String,
    /// The owner is one person, so the picture is likely a face.
    pub person: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct File {
    pub name: String,
    pub address: String,
    pub size: u64,
    /// SHA-256, when GitHub knows it.
    pub sha256: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Release {
    pub version: String,
    /// The ones for Windows, the best one first.
    pub files: Vec<File>,
}

impl Repo {
    fn pick(&self) -> Option<&'static Pick> {
        picks().find(|(full, ..)| *full == self.full)
    }

    pub fn name(&self) -> &str {
        let last = || self.full.rsplit('/').next().unwrap_or_default();
        self.pick().map_or_else(last, |(_, name, _)| name)
    }

    pub fn owner(&self) -> &str {
        self.full.split_once('/').map_or("", |(owner, _)| owner)
    }

    /// A pick of ours has its logo, if there is one, and no face.
    pub fn icon(&self, album: &Album) -> String {
        let known = self.pick().filter(|_| self.person);
        let logo =
            known.and_then(|(_, name, _)| album.icon(&format!("{name}.{name}").replace(' ', "")));
        logo.unwrap_or_else(|| self.picture.clone())
    }

    /// What it is for, in our words if it is one of our picks.
    pub fn words(&self) -> Option<&'static str> {
        self.pick().map(|(_, _, words)| *words)
    }

    pub fn page(&self) -> String {
        format!("https://github.com/{}", self.full)
    }

    pub fn answer(&self) -> String {
        format!("https://api.github.com/repos/{}", self.full)
    }

    /// More than the newest one: that may be a test version.
    pub fn releases(&self) -> String {
        format!("{}/releases?per_page=10", self.answer())
    }

    fn read(json: &Value) -> Option<Self> {
        let picture = json["owner"]["avatar_url"].as_str().unwrap_or_default();
        let ours = picture.starts_with("https://avatars.githubusercontent.com/");
        Some(Self {
            full: named(json["full_name"].as_str()?)?,
            about: words(json["description"].as_str().unwrap_or_default()),
            stars: json["stargazers_count"].as_u64().unwrap_or_default(),
            picture: if ours {
                format!("{picture}&s=160")
            } else {
                String::new()
            },
            person: json["owner"]["type"] == "User",
        })
    }

    pub fn parse(json: &[u8]) -> Option<Self> {
        Self::read(&serde_json::from_slice(json).ok()?)
    }

    pub fn parse_list(json: &[u8]) -> Option<Vec<Self>> {
        let json: Value = serde_json::from_slice(json).ok()?;
        let items = json["items"].as_array()?;
        Some(items.iter().filter_map(Self::read).collect())
    }
}

/// Without the little pictures, which Windows' plain text cannot draw.
fn words(text: &str) -> String {
    let picture =
        |c: char| matches!(c, '\u{200d}' | '\u{2600}'..='\u{27bf}' | '\u{fe0f}' | '\u{1f000}'..);
    let text: Vec<&str> = text
        .split(picture)
        .flat_map(str::split_whitespace)
        .collect();
    text.join(" ")
}

/// `owner/name`, when it is one.
fn named(text: &str) -> Option<String> {
    let (owner, name) = text.split_once('/')?;
    let plain = |part: &str| {
        !part.is_empty()
            && !part.starts_with('.')
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    (plain(owner) && plain(name)).then(|| text.to_string())
}

/// The project a pasted link is about.
pub fn linked(text: &str) -> Option<String> {
    let text = text.trim();
    let text = text.strip_prefix("https://").unwrap_or(text);
    let text = text.strip_prefix("www.").unwrap_or(text);
    let path = text.strip_prefix("github.com/")?;
    let mut parts = path.split(['/', '?', '#']);
    let (owner, name) = (parts.next()?, parts.next()?);
    named(&format!(
        "{owner}/{}",
        name.strip_suffix(".git").unwrap_or(name)
    ))
}

/// A project, its name, and what it is for.
type Pick = (&'static str, &'static str, &'static str);

/// What stands there before anyone searches. Picked by hand: the most starred
/// projects for Windows include tools that break its licence or its safety.
pub const SHELVES: &[(&str, &[Pick])] = &[
    (
        "Handy tools",
        &[
            ("microsoft/PowerToys", "PowerToys", "Extras for Windows"),
            (
                "localsend/localsend",
                "LocalSend",
                "Send files to your phone",
            ),
            ("files-community/Files", "Files", "A nicer file explorer"),
            ("ShareX/ShareX", "ShareX", "Screenshots and clips"),
            (
                "Flow-Launcher/Flow.Launcher",
                "Flow Launcher",
                "Open things by typing",
            ),
            ("QL-Win/QuickLook", "QuickLook", "Space bar shows a file"),
            ("rustdesk/rustdesk", "RustDesk", "Use a PC from far away"),
            ("hluk/CopyQ", "CopyQ", "Remembers what you copy"),
            (
                "keepassxreboot/keepassxc",
                "KeePassXC",
                "Passwords, kept offline",
            ),
            (
                "amir1376/ab-download-manager",
                "AB Download Manager",
                "Faster downloads",
            ),
            ("qarmin/czkawka", "Czkawka", "Finds double files"),
            ("pbatard/rufus", "Rufus", "Make a USB stick to boot"),
            (
                "zhongyang219/TrafficMonitor",
                "TrafficMonitor",
                "Net speed in the taskbar",
            ),
            (
                "srwi/EverythingToolbar",
                "EverythingToolbar",
                "Find files from the taskbar",
            ),
        ],
    ),
    (
        "Make things",
        &[
            ("upscayl/upscayl", "Upscayl", "Make small pictures sharp"),
            (
                "mifi/lossless-cut",
                "LosslessCut",
                "Cut videos without loss",
            ),
            ("obsproject/obs-studio", "OBS Studio", "Record and stream"),
            (
                "NickeManarin/ScreenToGif",
                "ScreenToGif",
                "Record the screen as a GIF",
            ),
            (
                "Orama-Interactive/Pixelorama",
                "Pixelorama",
                "Draw pixel art",
            ),
            (
                "JannisX11/blockbench",
                "Blockbench",
                "3D models made of blocks",
            ),
            ("HandBrake/HandBrake", "HandBrake", "Make videos smaller"),
            ("audacity/audacity", "Audacity", "Record and cut sound"),
            ("LMMS/lmms", "LMMS", "Make beats and songs"),
            ("jgraph/drawio-desktop", "draw.io", "Draw diagrams"),
            ("FreeCAD/FreeCAD", "FreeCAD", "Design parts to build"),
            ("prusa3d/PrusaSlicer", "PrusaSlicer", "Get 3D prints ready"),
            (
                "OrcaSlicer/OrcaSlicer",
                "OrcaSlicer",
                "3D prints on any printer",
            ),
            (
                "SubtitleEdit/subtitleedit",
                "Subtitle Edit",
                "Write and fix subtitles",
            ),
        ],
    ),
    (
        "Play",
        &[
            (
                "PrismLauncher/PrismLauncher",
                "Prism Launcher",
                "Minecraft with mods",
            ),
            (
                "Heroic-Games-Launcher/HeroicGamesLauncher",
                "Heroic Games Launcher",
                "Epic, GOG and Amazon games",
            ),
            ("JosefNemec/Playnite", "Playnite", "All launchers in one"),
            ("ppy/osu", "osu!", "Click to the rhythm"),
            (
                "Anuken/Mindustry",
                "Mindustry",
                "Build factories, defend them",
            ),
            (
                "OpenRCT2/OpenRCT2",
                "OpenRCT2",
                "RollerCoaster Tycoon 2, better",
            ),
            ("OpenTTD/OpenTTD", "OpenTTD", "Run trains, planes and ships"),
            ("luanti-org/luanti", "Luanti", "Block worlds you can change"),
            (
                "supertuxkart/stk-code",
                "SuperTuxKart",
                "Kart racing with friends",
            ),
            (
                "SuperTux/supertux",
                "SuperTux",
                "Jump and run with a penguin",
            ),
            (
                "endless-sky/endless-sky",
                "Endless Sky",
                "Trade and fight in space",
            ),
            ("yairm210/Unciv", "Unciv", "Build a civilisation"),
            (
                "CleverRaven/Cataclysm-DDA",
                "Cataclysm: DDA",
                "Survive after the end",
            ),
            ("hrydgard/ppsspp", "PPSSPP", "Play your PSP games"),
            ("mgba-emu/mgba", "mGBA", "Play your Game Boy games"),
            (
                "moonlight-stream/moonlight-qt",
                "Moonlight",
                "Stream games from your PC",
            ),
        ],
    ),
    (
        "Learn and write",
        &[
            ("laurent22/joplin", "Joplin", "Notes on every device"),
            ("ankitects/anki", "Anki", "Flashcards that stick"),
            ("logseq/logseq", "Logseq", "Notes as a list of thoughts"),
            ("siyuan-note/siyuan", "SiYuan", "Notes in small blocks"),
            ("TriliumNext/Trilium", "Trilium", "A big tree of notes"),
            (
                "AppFlowy-IO/AppFlowy",
                "AppFlowy",
                "Like Notion, on your PC",
            ),
            ("toeverything/AFFiNE", "AFFiNE", "Notes and a whiteboard"),
            ("marktext/marktext", "MarkText", "Write in Markdown"),
            ("Zettlr/Zettlr", "Zettlr", "Write papers and essays"),
            ("xournalpp/xournalpp", "Xournal++", "Handwriting and PDFs"),
            ("kovidgoyal/calibre", "calibre", "Your e-book library"),
            (
                "Stirling-Tools/Stirling-PDF",
                "Stirling PDF",
                "Join, split and sign PDFs",
            ),
            (
                "super-productivity/super-productivity",
                "Super Productivity",
                "To-dos with a timer",
            ),
            ("hiroi-sora/Umi-OCR", "Umi-OCR", "Copy text out of pictures"),
            (
                "xiaoyifang/goldendict-ng",
                "GoldenDict-ng",
                "Look up words offline",
            ),
        ],
    ),
    (
        "Listen and watch",
        &[
            ("clsid2/mpc-hc", "MPC-HC", "Small, quick video player"),
            (
                "FreeTubeApp/FreeTube",
                "FreeTube",
                "YouTube without tracking",
            ),
            (
                "jellyfin/jellyfin-desktop",
                "Jellyfin",
                "Your own films at home",
            ),
            ("nukeop/nuclear", "Nuclear", "Music from free sources"),
            (
                "strawberrymusicplayer/strawberry",
                "Strawberry",
                "For big music collections",
            ),
            ("musescore/MuseScore", "MuseScore", "Write sheet music"),
        ],
    ),
    (
        "Build software",
        &[
            ("VSCodium/vscodium", "VSCodium", "VS Code without tracking"),
            ("zed-industries/zed", "Zed", "A very fast code editor"),
            (
                "notepad-plus-plus/notepad-plus-plus",
                "Notepad++",
                "A sharper Notepad",
            ),
            ("desktop/desktop", "GitHub Desktop", "Git without commands"),
            (
                "git-for-windows/git",
                "Git for Windows",
                "Keep versions of code",
            ),
            ("godotengine/godot", "Godot Engine", "Make your own games"),
            (
                "microsoft/terminal",
                "Windows Terminal",
                "Windows' own terminal",
            ),
            ("wezterm/wezterm", "WezTerm", "A terminal with tabs"),
            ("nushell/nushell", "Nushell", "A shell that knows tables"),
            ("neovim/neovim", "Neovim", "Edit with keys only"),
            ("usebruno/bruno", "Bruno", "Try out web APIs"),
            ("dbeaver/dbeaver", "DBeaver", "Look into databases"),
            (
                "sqlitebrowser/sqlitebrowser",
                "DB Browser for SQLite",
                "Open SQLite files",
            ),
            ("WerWolv/ImHex", "ImHex", "See the bytes in a file"),
        ],
    ),
    (
        "AI on your PC",
        &[
            ("ollama/ollama", "Ollama", "Run AI models yourself"),
            ("janhq/jan", "Jan", "Chat with AI offline"),
            ("LostRuins/koboldcpp", "KoboldCpp", "AI stories in one file"),
        ],
    ),
];

fn picks() -> impl Iterator<Item = &'static Pick> {
    SHELVES.iter().flat_map(|(_, picks)| *picks)
}

/// The question for `words`, or for our picks.
pub fn search(words: &str) -> String {
    let (query, sort) = if words.is_empty() {
        let picks = picks().map(|(pick, ..)| format!("repo:{pick} "));
        // Some of them began as a copy of another project.
        (picks.collect::<String>() + "fork:true", "")
    } else {
        (words.to_string(), "")
    };
    let mut escaped = String::new();
    for byte in query.bytes() {
        if byte.is_ascii_alphanumeric() {
            escaped.push(byte.into());
        } else {
            escaped.push_str(&format!("%{byte:02X}"));
        }
    }
    format!("https://api.github.com/search/repositories?per_page=100&q={escaped}{sort}")
}

impl Release {
    /// The newest finished version, or the newest test version if there is
    /// nothing else.
    pub fn parse(json: &[u8]) -> Option<Self> {
        let json: Value = serde_json::from_slice(json).ok()?;
        let all: Vec<&Value> = json
            .as_array()?
            .iter()
            .filter(|one| one["draft"] != true)
            .collect();
        let read = |release: &Value| {
            let assets = release["assets"].as_array().into_iter().flatten();
            let mut files: Vec<(i32, File)> = assets
                .filter_map(|asset| {
                    let name = asset["name"].as_str()?.to_string();
                    let address = asset["browser_download_url"].as_str()?.to_string();
                    let digest = asset["digest"].as_str();
                    let file = File {
                        size: asset["size"].as_u64().unwrap_or_default(),
                        sha256: digest
                            .and_then(|digest| digest.strip_prefix("sha256:"))
                            .map(str::to_lowercase),
                        name,
                        address,
                    };
                    let ours = file.address.starts_with("https://github.com/");
                    Some((fit(&file.name).filter(|_| ours)?, file))
                })
                .collect();
            files.sort_by_key(|(fit, _)| -fit);
            Self {
                version: release["tag_name"].as_str().unwrap_or_default().into(),
                files: files.into_iter().map(|(_, file)| file).collect(),
            }
        };
        let finished = all.iter().filter(|one| one["prerelease"] != true);
        let order = finished.chain(&all).map(|release| read(release));
        let mut order = order.peekable();
        let first = order.peek().cloned().unwrap_or_default();
        Some(order.find(|one| !one.files.is_empty()).unwrap_or(first))
    }
}

/// How well a file fits a normal Windows PC. `None` when it does not.
fn fit(name: &str) -> Option<i32> {
    let name = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
    let other = [
        "linux", "mac", "darwin", "osx", "android", "ubuntu", "debian", "freebsd", "source",
        "symbols", "pdb", "debug",
    ];
    if has(&other) {
        return None;
    }
    let end = name.rsplit_once('.')?.1;
    let mut fit = match end {
        "exe" => 40,
        "msi" => 38,
        "msix" | "msixbundle" | "appinstaller" => 30,
        "zip" | "7z" if has(&["win", "x64", "portable"]) => 20,
        _ => return None,
    };
    if has(&["setup", "install"]) {
        fit += 6;
    }
    if has(&["x64", "x86_64", "amd64", "win64"]) {
        fit += 4;
    }
    if has(&["arm64", "aarch64", "arm"]) {
        fit -= 30;
    } else if has(&["ia32", "win32", "x86.", "32bit", "32-bit", "i686", "i386"]) {
        fit -= 8;
    }
    Some(fit)
}

/// `name` as a file of its own, whatever a project calls it.
pub fn safe_name(name: &str) -> String {
    let bad = |c: char| c.is_control() || r#"\/:*?"<>|"#.contains(c);
    let name = name.replace(bad, "_");
    let name = name.trim_matches(|c: char| c == '.' || c.is_whitespace());
    let base = name.split('.').next().unwrap_or_default().to_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&base.as_str())
        || (base.len() == 4 && (base.starts_with("COM") || base.starts_with("LPT")));
    if name.is_empty() || device {
        return format!("download-{name}");
    }
    name.to_string()
}

/// `12.4k`, as GitHub writes it.
pub fn stars(count: u64) -> String {
    match count {
        0..1000 => count.to_string(),
        1000..100_000 => format!("{:.1}k", count as f64 / 1000.0),
        _ => format!("{}k", count / 1000),
    }
}

pub fn size(bytes: u64) -> String {
    match bytes {
        0..1_000_000 => format!("{} KB", bytes.div_ceil(1000)),
        1_000_000..1_000_000_000 => format!("{:.0} MB", bytes as f64 / 1e6),
        _ => format!("{:.1} GB", bytes as f64 / 1e9),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pasted_link_is_a_project() {
        let find = |text| linked(text).unwrap_or_default();
        assert_eq!(
            find("https://github.com/mifi/lossless-cut/releases/latest"),
            "mifi/lossless-cut"
        );
        assert_eq!(find(" github.com/a/b.git "), "a/b");
        for other in [
            "lossless cut",
            "https://github.com/a",
            "https://github.com/../b",
            "https://evil.com/github.com/a/b",
        ] {
            assert_eq!(linked(other), None, "{other}");
        }
        assert_eq!(words("\u{1f680} Fast \u{2728} app"), "Fast app");
        assert!(search("a&b c").ends_with("q=a%26b%20c"));
    }

    #[test]
    fn the_best_file_for_windows_is_first() {
        let asset = |name: &str| {
            serde_json::json!({"name": name, "size": 5, "digest": "sha256:AB",
                "browser_download_url": format!("https://github.com/a/b/{name}")})
        };
        let names = [
            "app-arm64.exe",
            "app-darwin.zip",
            "app-win-x64.zip",
            "app.exe.sha256",
            "app-ia32.exe",
            "app-setup-x64.exe",
            "app.msi",
            "app-x64.AppImage",
        ];
        let assets: Vec<_> = names.map(asset).into();
        let json = serde_json::json!([
            {"tag_name": "v3-beta", "prerelease": true, "assets": assets},
            {"tag_name": "v2", "assets": []},
            {"tag_name": "v1", "assets": assets},
        ]);
        let release = Release::parse(json.to_string().as_bytes()).unwrap();
        assert_eq!(release.version, "v1");
        let files: Vec<_> = release.files.iter().map(|file| &*file.name).collect();
        assert_eq!(
            files,
            [
                "app-setup-x64.exe",
                "app.msi",
                "app-ia32.exe",
                "app-win-x64.zip",
                "app-arm64.exe"
            ]
        );
        assert_eq!(release.files[0].sha256.as_deref(), Some("ab"));
        let none = Release::parse(br#"[{"tag_name": "v2", "assets": []}]"#).unwrap();
        assert_eq!((none.version.as_str(), none.files.len()), ("v2", 0));
    }

    #[test]
    fn a_file_name_stays_one_file_name() {
        assert_eq!(safe_name(r"..\..\a:b.exe"), "_.._a_b.exe");
        assert_eq!(safe_name("nul.exe"), "download-nul.exe");
        assert_eq!(safe_name("..."), "download-");
    }

    #[test]
    fn each_pick_stands_once_and_all_fit_in_one_answer() {
        let mut all: Vec<_> = picks().map(|(full, ..)| *full).collect();
        assert!(all.iter().all(|full| named(full).as_deref() == Some(*full)));
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), picks().count());
        assert!(all.len() <= 100);
    }
}
