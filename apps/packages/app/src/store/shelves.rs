//! Which apps stand where: the picks on the first page, the kinds, and what a
//! search finds.

use super::index::Catalog;
use super::pictures::Album;
use std::collections::HashSet;

/// The large one at the top, another one each day.
pub struct Pick {
    pub id: &'static str,
    pub words: &'static str,
    pub color: &'static str,
}

const fn pick(id: &'static str, color: &'static str, words: &'static str) -> Pick {
    Pick { id, words, color }
}

pub const PICKS: &[Pick] = &[
    pick(
        "KDE.Krita",
        "sakura",
        "Paint and draw with real brushes. Free, and good with a pen.",
    ),
    pick(
        "Anki.Anki",
        "sky",
        "Flashcards that come back just before you would forget them.",
    ),
    pick(
        "BlenderFoundation.Blender",
        "peach",
        "Make things in 3D, from a cup to a whole film. Free.",
    ),
    pick(
        "Obsidian.Obsidian",
        "lilac",
        "Notes that link to each other, in plain files on your PC.",
    ),
    pick(
        "Musescore.Musescore",
        "butter",
        "Write sheet music and hear it played back.",
    ),
    pick(
        "KDE.Kdenlive",
        "mint",
        "Cut and join videos. Free, with no watermark.",
    ),
    pick(
        "Inkscape.Inkscape",
        "periwinkle",
        "Draw logos and shapes that stay sharp at any size.",
    ),
];

/// A kind of app: its name, the apps that stand first, and its tags.
pub struct Kind {
    pub name: &'static str,
    /// On the first page.
    pub title: &'static str,
    /// The large one on its own page, in the kind's own colour.
    pub pick: Pick,
    first: &'static [&'static str],
    tags: &'static [&'static str],
}

pub const START: &[&str] = &[
    "Mozilla.Firefox",
    "Brave.Brave",
    "Discord.Discord",
    "Spotify.Spotify",
    "VideoLAN.VLC",
    "7zip.7zip",
    "Bitwarden.Bitwarden",
    "LocalSend.LocalSend",
    "Telegram.TelegramDesktop",
    "OpenWhisperSystems.Signal",
    "Mozilla.Thunderbird",
    "qBittorrent.qBittorrent",
];

/// What the apps that stand first are for, on their cards.
const FOR: &[(&str, &str)] = &[
    ("Mozilla.Firefox", "Browse the web"),
    ("Brave.Brave", "Browse without ads"),
    ("Discord.Discord", "Talk with friends"),
    ("Spotify.Spotify", "Music and podcasts"),
    ("VideoLAN.VLC", "Plays any video"),
    ("7zip.7zip", "Opens zip files"),
    ("Bitwarden.Bitwarden", "Keeps your passwords"),
    ("LocalSend.LocalSend", "Send files to your phone"),
    ("Telegram.TelegramDesktop", "Chats and groups"),
    ("OpenWhisperSystems.Signal", "Private messages"),
    ("Mozilla.Thunderbird", "Mail and calendar"),
    ("qBittorrent.qBittorrent", "Download torrents"),
    ("Valve.Steam", "Buy and play PC games"),
    ("EpicGames.EpicGamesLauncher", "Fortnite and free games"),
    ("PrismLauncher.PrismLauncher", "Minecraft with mods"),
    ("ElectronicArts.EADesktop", "The Sims, FC and Apex"),
    ("Ubisoft.Connect", "Assassin's Creed and more"),
    ("Roblox.Roblox", "Games made by players"),
    ("Libretro.RetroArch", "Play old console games"),
    ("Playnite.Playnite", "All launchers in one"),
    ("Mojang.MinecraftLauncher", "The official Minecraft"),
    ("ppy.osu", "Click to the rhythm"),
    ("GOG.Galaxy", "Games without copy locks"),
    ("Blizzard.BattleNet", "Overwatch, WoW and Diablo"),
    ("BlenderFoundation.Blender", "Make things in 3D"),
    ("KDE.Krita", "Paint and draw"),
    ("GIMP.GIMP.3", "Edit photos"),
    ("Inkscape.Inkscape", "Draw logos and shapes"),
    ("OBSProject.OBSStudio", "Record and stream"),
    ("Audacity.Audacity", "Record and cut sound"),
    ("Figma.Figma", "Design apps and websites"),
    ("Canva.Canva", "Posters and slides, fast"),
    ("KDE.Kdenlive", "Edit videos"),
    ("dotPDN.PaintDotNet", "Simple photo editing"),
    ("FreeCAD.FreeCAD", "Design parts to build"),
    ("HandBrake.HandBrake", "Make videos smaller"),
    ("Anki.Anki", "Flashcards that stick"),
    ("Notion.Notion", "Notes and plans online"),
    ("Obsidian.Obsidian", "Notes that link up"),
    ("TheDocumentFoundation.LibreOffice", "Free office apps"),
    ("DigitalScholar.Zotero", "Keep and cite sources"),
    ("GeoGebra.Classic", "Graphs and geometry"),
    ("calibre.calibre", "Your e-book library"),
    ("Xournal++.Xournal++", "Handwriting and PDFs"),
    ("Joplin.Joplin", "Notes on every device"),
    ("Musescore.Musescore", "Write sheet music"),
    ("AIMP.AIMP", "Light music player"),
    ("PeterPawlowski.foobar2000", "Music, your way"),
    ("Stremio.Stremio", "Films and series"),
    ("Plex.Plex", "Your films on any screen"),
    ("LMMS.LMMS", "Make beats and songs"),
    ("Microsoft.PowerToys", "Extras for Windows"),
    ("ShareX.ShareX", "Screenshots and clips"),
    ("voidtools.Everything", "Find any file at once"),
    ("KeePassXCTeam.KeePassXC", "Passwords, kept offline"),
    ("WinDirStat.WinDirStat", "See what fills your disk"),
    ("REALiX.HWiNFO", "Heat, fans and parts"),
    ("Rufus.Rufus", "Make a USB stick to boot"),
    ("CPUID.CPU-Z", "What is in your PC"),
    ("Flow-Launcher.Flow-Launcher", "Open things by typing"),
    ("Microsoft.VisualStudioCode", "The usual code editor"),
    ("Git.Git", "Keep versions of code"),
    ("GitHub.GitHubDesktop", "Git without commands"),
    ("Notepad++.Notepad++", "A sharper Notepad"),
    ("ZedIndustries.Zed", "A very fast code editor"),
    ("GodotEngine.GodotEngine", "Make your own games"),
    ("Rustlang.Rustup", "Tools for Rust"),
    ("Docker.DockerDesktop", "Run things in containers"),
    ("Microsoft.WSL", "Linux inside Windows"),
    ("OpenJS.NodeJS.LTS", "Run JavaScript"),
    (
        "Microsoft.VisualStudio.BuildTools",
        "For C++, and Rust needs it",
    ),
    ("Microsoft.DotNet.SDK.10", "C# for apps and games"),
    ("GoLang.Go", "Small, fast servers"),
    (
        "EclipseAdoptium.Temurin.25.JDK",
        "For Java and Minecraft mods",
    ),
    ("Anthropic.ClaudeCode", "Claude in your terminal"),
    ("OpenAI.Codex", "ChatGPT in your terminal"),
    ("MistralAI.MistralVibe", "Mistral in your terminal"),
    ("Unity.UnityHub", "Games in 2D and 3D"),
    ("Google.AndroidStudio", "Make Android apps"),
    ("Anysphere.Cursor", "An editor built around AI"),
    ("GitHub.cli", "GitHub in your terminal"),
    (
        "DBBrowserForSQLite.DBBrowserForSQLite",
        "Look inside databases",
    ),
];

pub fn words(id: &str) -> Option<&'static str> {
    let found = FOR.iter().find(|(one, _)| one.eq_ignore_ascii_case(id));
    found.map(|(_, words)| *words)
}

pub const KINDS: &[Kind] = &[
    Kind {
        name: "Games",
        title: "Play",
        pick: pick(
            "PrismLauncher.PrismLauncher",
            "mint",
            "Every Minecraft of yours in one place, each with its own mods.",
        ),
        first: &[
            "Valve.Steam",
            "EpicGames.EpicGamesLauncher",
            "PrismLauncher.PrismLauncher",
            "ElectronicArts.EADesktop",
            "Ubisoft.Connect",
            "Roblox.Roblox",
            "Libretro.RetroArch",
            "Playnite.Playnite",
            "Mojang.MinecraftLauncher",
            "ppy.osu",
            "GOG.Galaxy",
            "Blizzard.BattleNet",
        ],
        tags: &["game", "games", "gaming", "emulator", "game-launcher"],
    },
    Kind {
        name: "Create",
        title: "Make things",
        pick: pick(
            "KDE.Krita",
            "sakura",
            "Paint and draw with real brushes. Free, and good with a pen.",
        ),
        first: &[
            "BlenderFoundation.Blender",
            "KDE.Krita",
            "GIMP.GIMP.3",
            "Inkscape.Inkscape",
            "OBSProject.OBSStudio",
            "Audacity.Audacity",
            "Figma.Figma",
            "Canva.Canva",
            "KDE.Kdenlive",
            "dotPDN.PaintDotNet",
            "FreeCAD.FreeCAD",
            "HandBrake.HandBrake",
        ],
        tags: &[
            "3d",
            "animation",
            "cad",
            "design",
            "drawing",
            "graphics",
            "image-editor",
            "painting",
            "photo-editor",
            "photography",
            "video-editor",
            "video-editing",
        ],
    },
    Kind {
        name: "Study",
        title: "Learn and write",
        pick: pick(
            "Obsidian.Obsidian",
            "lilac",
            "Notes that link to each other, in plain files on your PC.",
        ),
        first: &[
            "Anki.Anki",
            "Obsidian.Obsidian",
            "Notion.Notion",
            "TheDocumentFoundation.LibreOffice",
            "DigitalScholar.Zotero",
            "GeoGebra.Classic",
            "calibre.calibre",
            "Xournal++.Xournal++",
            "Joplin.Joplin",
        ],
        tags: &[
            "dictionary",
            "ebook",
            "education",
            "flashcards",
            "language-learning",
            "learning",
            "math",
            "note",
            "notes",
            "note-taking",
            "office",
            "pdf",
            "school",
            "translation",
        ],
    },
    Kind {
        name: "Music and video",
        title: "Listen and watch",
        pick: pick(
            "LMMS.LMMS",
            "butter",
            "Make your own beats and songs, with synths and drums inside.",
        ),
        first: &[
            "Spotify.Spotify",
            "VideoLAN.VLC",
            "Musescore.Musescore",
            "AIMP.AIMP",
            "PeterPawlowski.foobar2000",
            "Stremio.Stremio",
            "Plex.Plex",
            "LMMS.LMMS",
        ],
        tags: &[
            "media-player",
            "movie",
            "music",
            "music-player",
            "player",
            "podcast",
            "streaming",
        ],
    },
    Kind {
        name: "Tools",
        title: "Handy tools",
        pick: pick(
            "Microsoft.PowerToys",
            "peach",
            "Small extras that Windows should have had. Made by Microsoft.",
        ),
        first: &[
            "Microsoft.PowerToys",
            "ShareX.ShareX",
            "voidtools.Everything",
            "KeePassXCTeam.KeePassXC",
            "WinDirStat.WinDirStat",
            "REALiX.HWiNFO",
            "Rufus.Rufus",
            "CPUID.CPU-Z",
            "Flow-Launcher.Flow-Launcher",
        ],
        tags: &[
            "archive",
            "backup",
            "compression",
            "file-manager",
            "file-sharing",
            "password-manager",
            "screenshot",
            "tool",
            "tools",
            "utilities",
            "utility",
        ],
    },
    Kind {
        name: "Code",
        title: "Build software",
        pick: pick(
            "ZedIndustries.Zed",
            "periwinkle",
            "A code editor that opens at once and never makes you wait.",
        ),
        first: &[
            "Microsoft.VisualStudioCode",
            "Git.Git",
            "GitHub.GitHubDesktop",
            "Notepad++.Notepad++",
            "ZedIndustries.Zed",
            "GodotEngine.GodotEngine",
            "Rustlang.Rustup",
            "Docker.DockerDesktop",
            "OpenJS.NodeJS.LTS",
        ],
        tags: &[
            "code-editor",
            "developer-tools",
            "development",
            "git",
            "ide",
            "programming",
        ],
    },
];

pub fn known(catalog: &Catalog, ids: &[&str]) -> Vec<usize> {
    ids.iter().filter_map(|id| catalog.find(id)).collect()
}

/// The newest apps of the list, one of each maker. Ones with an icon only,
/// unless there are too few.
pub fn newest(catalog: &Catalog, album: &Album, count: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..catalog.apps.len()).collect();
    order.sort_by_key(|index| -catalog.apps[*index].number);
    // The newest 300 are a few weeks' worth.
    order.truncate(300);
    let ids = ids(catalog);
    order.retain(|index| !is_variant(&ids, &catalog.apps[*index].id));
    order.sort_by_key(|index| album.icon(&catalog.apps[*index].id).is_none());
    let mut makers = HashSet::new();
    order.retain(|index| {
        let maker = catalog.apps[*index].id.split('.').next();
        makers.insert(maker.unwrap_or_default().to_lowercase())
    });
    order.truncate(count);
    order
}

/// Everything of a kind: our picks, then those with an icon, by name.
pub fn of_kind(catalog: &Catalog, album: &Album, kind: &Kind) -> Vec<usize> {
    let mut all = known(catalog, kind.first);
    let tagged: HashSet<i64> = catalog
        .tags
        .iter()
        .filter(|(_, tag)| kind.tags.contains(&tag.as_str()))
        .map(|(number, _)| *number)
        .collect();
    let ids = ids(catalog);
    let mut rest: Vec<usize> = (0..catalog.apps.len())
        .filter(|index| {
            let app = &catalog.apps[*index];
            app.tags.iter().any(|tag| tagged.contains(tag))
                && !is_variant(&ids, &app.id)
                && !all.contains(index)
        })
        .collect();
    // Of `Maker.App.2024` and `Maker.App.2026` only the newest stays.
    rest.sort_by_key(|index| -catalog.apps[*index].number);
    let mut years = HashSet::new();
    rest.retain(|index| {
        let id = catalog.apps[*index].id.to_lowercase();
        let one = id.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
        years.insert(one.to_string())
    });
    rest.sort_by_cached_key(|index| {
        let app = &catalog.apps[*index];
        (album.icon(&app.id).is_none(), app.name.to_lowercase())
    });
    all.extend(rest);
    all
}

fn ids(catalog: &Catalog) -> HashSet<String> {
    let ids = catalog.apps.iter().map(|app| app.id.to_lowercase());
    ids.collect()
}

/// `Mozilla.Firefox.fr` is Firefox again, in French.
fn is_variant(ids: &HashSet<String>, id: &str) -> bool {
    let id = id.to_lowercase();
    let parent = id.rsplit_once('.').map(|(parent, _)| parent);
    parent.is_some_and(|parent| parent.contains('.') && ids.contains(parent))
}

/// The best first. Every word must be somewhere.
pub fn search(catalog: &Catalog, album: &Album, query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let ids = ids(catalog);
    let first = |id: &str| self::words(id).is_some();
    let mut found: Vec<_> = catalog
        .apps
        .iter()
        .enumerate()
        .filter_map(|(index, app)| {
            let (name, id) = (app.name.to_lowercase(), app.id.to_lowercase());
            let tagged = |word: &str| {
                let mut tags = app.tags.iter().filter_map(|tag| catalog.tags.get(tag));
                tags.any(|tag| tag == word)
            };
            let there = |word: &&str| name.contains(*word) || id.contains(*word) || tagged(word);
            if !words.iter().all(there) {
                return None;
            }
            let starts = |word: &str| {
                name.split(|c: char| !c.is_alphanumeric())
                    .any(|part| part.starts_with(word))
            };
            // "video" finds VLC before any app that is merely called Video.
            let known = first(&app.id) && words.iter().all(|word| starts(word) || tagged(word));
            let rank = if name == query || app.short.to_lowercase() == query || id == query {
                0
            } else if known || name.starts_with(&query) {
                1
            } else if words.iter().all(|word| starts(word)) {
                2
            } else if words.iter().all(|word| name.contains(word)) {
                3
            } else if words.iter().all(|word| id.contains(word)) {
                4
            } else {
                5
            };
            let plain = album.icon(&app.id).is_none();
            let less = (!first(&app.id), is_variant(&ids, &app.id));
            Some(((less.1, rank, less.0, plain, name.len()), index))
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, index)| index).collect()
}

#[cfg(test)]
mod tests {
    use super::super::index::App;
    use super::*;

    fn catalog(ids: &[(&str, &str, &[i64])]) -> Catalog {
        let apps = (0..).zip(ids).map(|(number, (id, name, tags))| App {
            id: (*id).into(),
            name: (*name).into(),
            number,
            tags: tags.to_vec(),
            ..App::default()
        });
        Catalog {
            apps: apps.collect(),
            tags: [(1, "music".into()), (2, "browser".into())].into(),
        }
    }

    #[test]
    fn every_app_that_stands_first_says_what_it_is_for() {
        let kinds = KINDS.iter().flat_map(|kind| kind.first);
        for id in START.iter().chain(kinds) {
            assert!(words(id).is_some(), "{id}");
        }
        assert!(KINDS.iter().all(|kind| kind.first.contains(&kind.pick.id)));
    }

    #[test]
    fn a_known_app_of_that_sort_comes_first() {
        let catalog = catalog(&[
            ("Some.Music", "Music Thing Player", &[]),
            ("Spotify.Spotify", "Spotify", &[1]),
        ]);
        assert_eq!(search(&catalog, &Album::default(), "music"), [1, 0]);
    }

    #[test]
    fn the_app_itself_comes_before_its_copies() {
        let catalog = catalog(&[
            ("Mozilla.Firefox.fr", "Mozilla Firefox (fr)", &[2]),
            ("Some.Helper", "Helper for Firefox", &[]),
            ("Mozilla.Firefox", "Mozilla Firefox", &[2]),
            ("Other.App", "Other", &[2]),
            ("Spotify.Spotify", "Spotify", &[1]),
        ]);
        let album = Album::default();
        assert_eq!(search(&catalog, &album, "firefox"), [2, 1, 0]);
        assert_eq!(search(&catalog, &album, "browser mozilla"), [2, 0]);
        assert!(search(&catalog, &album, "  ").is_empty());
        let music = KINDS.iter().find(|kind| kind.name.starts_with("Music"));
        assert_eq!(of_kind(&catalog, &album, music.unwrap()), [4]);
        assert_eq!(newest(&catalog, &album, 2), [4, 3]);
    }
}
