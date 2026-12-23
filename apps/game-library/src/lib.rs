//! Game Library: the games of every launcher on one wall. This part has no Windows
//! in it, except for `find` and `system`.

pub mod art;
pub mod graphics;
pub mod launchers;
pub mod library;
pub mod saved;
pub mod vdf;

#[cfg(windows)]
pub mod find;
#[cfg(windows)]
pub mod system;

/// Where a game comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Source {
    Steam,
    Epic,
    Xbox,
    Gog,
    Ea,
    Ubisoft,
    BattleNet,
    Riot,
    Rockstar,
    Amazon,
    /// Added by hand.
    Own,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Self::Steam => "Steam",
            Self::Epic => "Epic",
            Self::Xbox => "Xbox",
            Self::Gog => "GOG",
            Self::Ea => "EA",
            Self::Ubisoft => "Ubisoft",
            Self::BattleNet => "Battle.net",
            Self::Riot => "Riot",
            Self::Rockstar => "Rockstar",
            Self::Amazon => "Amazon",
            Self::Own => "Added",
        }
    }
}

/// How a game starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    /// An address that the launcher answers to.
    Address(String),
    /// A program, its arguments as one line, and the folder it starts in.
    Program {
        exe: String,
        arguments: String,
        folder: String,
    },
}

/// The picture that the launcher keeps on this PC.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Cover {
    #[default]
    None,
    Tall(String),
    Square(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    /// The same every time, such as `steam:620`.
    pub key: String,
    pub name: String,
    pub source: Source,
    /// Empty when the launcher does not say.
    pub folder: String,
    /// The program that draws the game, when that is known.
    pub exe: Option<String>,
    pub start: Start,
    pub cover: Cover,
    /// A wide picture, for the top of the window.
    pub wide: Option<String>,
    /// Seconds since 1970.
    pub last_played: Option<u64>,
    pub minutes: Option<u64>,
}

/// `folder` and `rest` with one backslash between them.
pub fn join(folder: &str, rest: &str) -> String {
    let folder = folder.replace('/', "\\");
    let rest = rest.replace('/', "\\");
    let (folder, rest) = (folder.trim_end_matches('\\'), rest.trim_start_matches('\\'));
    format!("{folder}\\{rest}")
}

/// The folder a file is in.
pub fn parent(path: &str) -> &str {
    path.rfind(['\\', '/']).map_or("", |end| &path[..end])
}

/// The last part of a path.
pub fn file_name(path: &str) -> &str {
    let path = path.trim_end_matches(['\\', '/']);
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Whether LyfeOS knows by itself that a program in this place is a game.
fn is_known_game(exe: &str) -> bool {
    resource_engine::is_game_path(exe)
}
