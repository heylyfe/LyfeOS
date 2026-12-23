//! All games together: one entry for each, in a fixed order, and what the
//! search box and the buttons beside it leave over.

use crate::saved::Saved;
use crate::{file_name, Game, Source};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Filter {
    All,
    Favourites,
    /// One launcher, or the ones there is no room for.
    From(Vec<Source>),
    Hidden,
}

/// Puts one user's own names, times and games into what was found, and leaves
/// out what is there twice.
pub fn collect(found: Vec<Game>, saved: &Saved) -> Vec<Game> {
    let mut games: Vec<Game> = Vec::new();
    let mut folders: Vec<String> = Vec::new();
    for mut game in found.into_iter().chain(saved.own_games()) {
        let folder = folder_key(&game.folder);
        // An EA game bought on Steam is in both lists. The first one wins.
        let twice = !folder.is_empty()
            && game.source != Source::Own
            && folders
                .iter()
                .any(|other| folder.starts_with(other) || other.starts_with(&folder));
        if twice || games.iter().any(|other| other.key == game.key) {
            continue;
        }
        if !folder.is_empty() && game.source != Source::Own {
            folders.push(folder);
        }
        if let Some(about) = saved.games.get(&game.key) {
            game.last_played = game.last_played.max(about.played);
        }
        games.push(game);
    }
    games.sort_by(|a, b| {
        let name = |game: &Game| game.name.to_lowercase();
        b.last_played
            .cmp(&a.last_played)
            .then_with(|| name(a).cmp(&name(b)))
    });
    games
}

/// Lower case with one backslash at the end, so that `D:\A` is not in `D:\AB`.
fn folder_key(folder: &str) -> String {
    let folder = folder.replace('/', "\\").to_lowercase();
    let folder = folder.trim_end_matches('\\');
    // A whole drive says nothing about one game.
    if folder.len() < 4 {
        return String::new();
    }
    format!("{folder}\\")
}

/// The places of the games that belong on the wall now.
pub fn shown(games: &[Game], saved: &Saved, filter: &Filter, query: &str) -> Vec<usize> {
    let words: Vec<String> = query.split_whitespace().map(fold).collect();
    let fits = |game: &Game| {
        let about = saved.about(&game.key);
        let there = match filter {
            Filter::Hidden => about.hidden,
            _ if about.hidden => false,
            Filter::All => true,
            Filter::Favourites => about.favourite,
            Filter::From(sources) => sources.contains(&game.source),
        };
        let name = fold(&game.name);
        there && words.iter().all(|word| name.contains(word.as_str()))
    };
    (0..games.len()).filter(|at| fits(&games[*at])).collect()
}

/// Lower case letters and digits only: "spiderman" finds "Spider-Man".
fn fold(text: &str) -> String {
    text.chars()
        .filter(|letter| letter.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The buttons beside the search box, each with its words. `room` is how many
/// launchers fit; the smallest ones share one button.
pub fn filters(games: &[Game], saved: &Saved, room: usize) -> Vec<(Filter, String)> {
    let count = |filter: &Filter| shown(games, saved, filter, "").len();
    let mut list = vec![(Filter::All, format!("All {}", count(&Filter::All)))];
    let mut add = |filter: Filter, name: &str| {
        let count = count(&filter);
        if count > 0 {
            list.push((filter, format!("{name} {count}")));
        }
    };
    add(Filter::Favourites, "Favourites");
    let mut sources: Vec<Source> = games.iter().map(|game| game.source).collect();
    sources.sort();
    sources.dedup();
    let of = |source: &Source| Filter::From(vec![*source]);
    sources.retain(|source| count(&of(source)) > 0);
    sources.sort_by_key(|source| std::cmp::Reverse(count(&of(source))));
    // "Other" needs a place too.
    let alone = if sources.len() > room {
        room.saturating_sub(1)
    } else {
        sources.len()
    };
    let rest = sources.split_off(alone);
    for source in sources {
        add(of(&source), source.name());
    }
    if !rest.is_empty() {
        add(Filter::From(rest), "Other");
    }
    add(Filter::Hidden, "Hidden");
    list
}

/// "Played yesterday, 64 hours in all. From Steam."
pub fn about(game: &Game, now: u64) -> String {
    let when = game.last_played.map(|time| {
        // The PC's own midnight does not matter much here; whole days do.
        match now.saturating_sub(time) / 86_400 {
            0 => "Played today".to_owned(),
            1 => "Played yesterday".to_owned(),
            days @ 2..=13 => format!("Played {days} days ago"),
            days @ 14..=59 => format!("Played {} weeks ago", days / 7),
            days @ 60..=729 => format!("Played {} months ago", days / 30),
            days => format!("Played {} years ago", days / 365),
        }
    });
    let long = game
        .minutes
        .filter(|minutes| *minutes > 0)
        .map(|minutes| match minutes {
            1 => "1 minute in all".to_owned(),
            2..=119 => format!("{minutes} minutes in all"),
            _ => format!("{} hours in all", minutes / 60),
        });
    let from = match game.source {
        Source::Own => "Added by you".to_owned(),
        source => format!("From {}", source.name()),
    };
    match (when, long) {
        (Some(when), Some(long)) => format!("{when}, {long}. {from}."),
        (Some(only), None) | (None, Some(only)) => format!("{only}. {from}."),
        (None, None) => format!("{from}."),
    }
}

/// A number that is always the same for one game, to pick its drawn cover.
pub fn mark_of(key: &str) -> u32 {
    let start = 0x811C_9DC5_u32;
    let hash = key.bytes().fold(start, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    // The low bits alone are much alike for keys that differ in one letter.
    hash ^ hash >> 15
}

/// A name for a game added by hand, from its file.
pub fn name_of(exe: &str) -> String {
    let file = file_name(exe);
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    let name = stem.replace(['_', '-'], " ");
    let mut letters = name.trim().chars();
    let first = letters.next().map(char::to_uppercase);
    first.into_iter().flatten().chain(letters).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cover, Start};

    fn game(source: Source, name: &str, folder: &str, played: u64) -> Game {
        Game {
            key: format!("{}:{name}", source.name()),
            name: name.into(),
            source,
            folder: folder.into(),
            exe: None,
            start: Start::Address(String::new()),
            cover: Cover::None,
            wide: None,
            last_played: (played > 0).then_some(played),
            minutes: None,
        }
    }

    #[test]
    fn a_game_in_two_launchers_is_there_once_and_the_newest_is_first() {
        let found = vec![
            game(Source::Steam, "Battlefield 6", r"D:\Steam\BF6", 5),
            game(Source::Steam, "Portal", r"D:\Steam\BF", 9),
            game(Source::Ea, "Battlefield", r"d:/steam/bf6/", 0),
            game(Source::Epic, "Zelda", "", 0),
            game(Source::Epic, "Anno", "", 0),
        ];
        let names: Vec<_> = collect(found, &Saved::default())
            .into_iter()
            .map(|game| game.name)
            .collect();
        assert_eq!(names, ["Portal", "Battlefield 6", "Anno", "Zelda"]);
    }

    #[test]
    fn hidden_games_are_only_under_hidden_and_small_launchers_share() {
        let mut saved = Saved::default();
        let games = [
            game(Source::Steam, "Spider-Man", "", 0),
            game(Source::Steam, "Hades", "", 0),
            game(Source::Epic, "Control", "", 0),
            game(Source::Gog, "Gothic", "", 0),
        ];
        saved.change(&games[1].key, |about| about.hidden = true);
        assert_eq!(shown(&games, &saved, &Filter::All, "spiderman"), [0]);
        assert!(shown(&games, &saved, &Filter::All, "hades").is_empty());
        let words = |room| -> Vec<String> {
            filters(&games, &saved, room)
                .into_iter()
                .map(|(_, words)| words)
                .collect()
        };
        assert_eq!(
            words(3),
            ["All 3", "Steam 1", "Epic 1", "GOG 1", "Hidden 1"]
        );
        assert_eq!(words(2), ["All 3", "Steam 1", "Other 2", "Hidden 1"]);
    }

    #[test]
    fn a_program_gets_a_name() {
        assert_eq!(name_of(r"C:\Games\my_old-game.v2.exe"), "My old game.v2");
        assert_eq!(name_of(""), "");
    }

    #[test]
    fn a_game_says_when_and_how_long() {
        let mut one = game(Source::Steam, "a", "", 1_000_000);
        one.minutes = Some(64 * 60 + 5);
        assert_eq!(
            about(&one, 1_000_000 + 90_000),
            "Played yesterday, 64 hours in all. From Steam."
        );
        one.last_played = None;
        one.minutes = None;
        assert_eq!(about(&one, 0), "From Steam.");
    }
}
