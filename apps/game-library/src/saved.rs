//! What one user changed in Game Library: `%APPDATA%\LyfeOS\GameLibrary\games.json`. No
//! launcher's own files are ever written.

use crate::{is_known_game, join, parent, Cover, Game, Source, Start};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct About {
    pub favourite: bool,
    pub hidden: bool,
    /// Notifications and background apps do not wait for this game.
    pub loud: bool,
    /// A cover of the user's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    /// When it was last started from here, in seconds since 1970.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub played: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Own {
    pub name: String,
    pub exe: String,
}

/// Session reads this part, to know which programs are games. Folders end in a
/// backslash; everything is in lower case.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Quiet {
    pub on: Vec<String>,
    pub off: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub games: BTreeMap<String, About>,
    pub own: Vec<Own>,
    pub quiet: Quiet,
}

impl Saved {
    /// A missing file is an empty one. A broken one is an error, so that it is
    /// not written over.
    pub fn read(file: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(file) {
            Ok(text) => serde_json::from_str(&text).map_err(|error| error.to_string()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.to_string()),
        }
    }

    /// Written beside it first, so that a crash cannot leave half a file.
    pub fn write(&self, file: &Path) -> std::io::Result<()> {
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let new = file.with_extension("new");
        std::fs::write(&new, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(new, file)
    }

    pub fn about(&self, key: &str) -> About {
        self.games.get(key).cloned().unwrap_or_default()
    }

    pub fn change(&mut self, key: &str, change: impl FnOnce(&mut About)) {
        let mut about = self.about(key);
        change(&mut about);
        if about == About::default() {
            self.games.remove(key);
        } else {
            self.games.insert(key.to_owned(), about);
        }
    }

    pub fn own_games(&self) -> Vec<Game> {
        let game = |own: &Own| Game {
            key: own_key(&own.exe),
            name: own.name.clone(),
            source: Source::Own,
            folder: parent(&own.exe).to_owned(),
            exe: Some(own.exe.clone()),
            start: Start::Program {
                exe: own.exe.clone(),
                arguments: String::new(),
                folder: parent(&own.exe).to_owned(),
            },
            cover: Cover::None,
            wide: None,
            last_played: None,
            minutes: None,
        };
        self.own.iter().map(game).collect()
    }

    /// The part for Session. A folder it already knows is left out.
    pub fn set_quiet(&mut self, games: &[Game]) {
        let mut quiet = Quiet::default();
        for game in games {
            // The folder of a game added by hand may hold anything.
            let place = match (game.source, &game.exe) {
                (Source::Own, Some(exe)) => exe.to_lowercase(),
                _ if game.folder.len() < 4 => continue,
                _ => join(&game.folder, "").to_lowercase(),
            };
            if self.about(&game.key).loud {
                quiet.off.push(place);
            } else if !is_known_game(&join(&place, "game.exe")) {
                quiet.on.push(place);
            }
        }
        self.quiet = quiet;
    }
}

pub fn own_key(exe: &str) -> String {
    format!("own:{}", exe.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reads_back_what_it_wrote_and_keeps_a_broken_file() {
        let folder =
            std::env::temp_dir().join(format!("game-library-saved-{}", std::process::id()));
        let file = folder.join("games.json");
        assert_eq!(Saved::read(&file), Ok(Saved::default()));
        let mut saved = Saved::default();
        saved.change("steam:1", |about| about.favourite = true);
        saved.change("steam:2", |_| {});
        assert_eq!(saved.games.len(), 1);
        saved.write(&file).unwrap();
        saved.write(&file).unwrap();
        assert_eq!(Saved::read(&file), Ok(saved));
        std::fs::write(&file, "{").unwrap();
        assert!(Saved::read(&file).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn session_hears_only_what_it_does_not_know() {
        let mut saved = Saved {
            own: vec![Own {
                name: "Doom".into(),
                exe: r"C:\Tools\Doom.exe".into(),
            }],
            ..Saved::default()
        };
        let mut games = saved.own_games();
        for (key, folder) in [
            ("steam:1", r"D:\steamapps\common\A"),
            ("gog:1", r"D:\My GOG\B"),
            ("steam:2", r"D:\steamapps\common\C"),
        ] {
            let mut game = games[0].clone();
            game.source = Source::Gog;
            game.key = key.into();
            game.folder = folder.into();
            games.push(game);
        }
        saved.change("steam:2", |about| about.loud = true);
        saved.set_quiet(&games);
        assert_eq!(saved.quiet.on, [r"c:\tools\doom.exe", r"d:\my gog\b\"]);
        assert_eq!(saved.quiet.off, [r"d:\steamapps\common\c\"]);
    }
}
