//! The covers that games have in a shop. What to ask, whom, and what the
//! answer says; `system` does the asking.

use crate::{Game, Source};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The addresses of one game's pictures.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Art {
    pub tall: Option<String>,
    pub square: Option<String>,
    pub wide: Option<String>,
}

impl Art {
    /// Keeps what is there and takes the rest from `other`.
    pub fn or(self, other: Self) -> Self {
        Self {
            tall: self.tall.or(other.tall),
            square: self.square.or(other.square),
            wide: self.wide.or(other.wide),
        }
    }
}

/// Looks for a game's pictures. `ask` gets the text at an address, and
/// `epic` is the Epic launcher's own list.
///
/// The game's own shop comes first. Most games are also on Steam or in the
/// Microsoft Store, which answer to a name without an account or a key.
pub fn look_up(game: &Game, epic: &str, ask: impl Fn(&str) -> Option<String>) -> Art {
    let id = game.key.split_once(':').map_or("", |(_, id)| id);
    let ask = |url: String| ask(&url).unwrap_or_default();
    let steam = |id: &str| steam_art(&ask(steam_address(id)));
    let mut art = match game.source {
        Source::Steam => return steam(id),
        Source::Epic => {
            let (tall, wide) = crate::launchers::epic_pictures(epic, &game.key);
            let square = None;
            Art { tall, square, wide }
        }
        Source::Gog if is_number(id) => gog_art(&ask(format!("https://api.gog.com/v2/games/{id}"))),
        _ => Art::default(),
    };
    art.tall = art.tall.or_else(|| twitch_cover(game.source, id));
    let name = encoded(&game.name);
    if art.tall.is_none() || art.wide.is_none() {
        let found = ask(format!(
            "https://store.steampowered.com/api/storesearch/?term={name}&l=english&cc=US"
        ));
        if let Some(id) = steam_match(&found, &game.name) {
            art = art.or(steam(&id));
        }
    }
    // Some games are only in the Xbox part of the store. The cover is the same.
    for system in ["Desktop", "Xbox"] {
        if art.tall.is_some() && art.wide.is_some() {
            break;
        }
        let found = ask(format!(
            "{MICROSOFT}/productFamilies/autosuggest?market=US&languages=en-US\
             &platformdependencyname=Windows.{system}&productFamilyNames=Games\
             &query={name}&topProducts=10"
        ));
        if let Some(id) = microsoft_match(&found, &game.name) {
            let about = format!("{MICROSOFT}/products?bigIds={id}&market=US&languages=en-US");
            art = art.or(microsoft_art(&ask(about)));
        }
    }
    art
}

const MICROSOFT: &str = "https://displaycatalog.mp.microsoft.com/v7.0";

fn is_number(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit())
}

/// For an address: everything but letters and digits as `%20`.
fn encoded(name: &str) -> String {
    let name: String = name.chars().filter(|c| !"™®©".contains(*c)).collect();
    let mut text = String::new();
    for byte in name.trim().bytes() {
        if byte.is_ascii_alphanumeric() {
            text.push(byte.into());
        } else {
            text.push_str(&format!("%{byte:02X}"));
        }
    }
    text
}

fn words(name: &str) -> Vec<String> {
    let plain: String = name
        .to_lowercase()
        .chars()
        .filter(|letter| !"™®©'’".contains(*letter))
        .map(|letter| {
            if letter.is_alphanumeric() {
                letter
            } else {
                ' '
            }
        })
        .collect();
    plain.split_whitespace().map(str::to_owned).collect()
}

/// The first one with this name. Else the first that has only words more or
/// less that do not make it another game: a wrong cover is worse than none.
fn matching(name: &str, mut found: Vec<(String, String)>) -> Option<String> {
    const SAME: &[&str] = &[
        "x", "pc", "for", "windows", "standard", "edition", "the", "game", "launcher",
    ];
    let name = words(name);
    if name.is_empty() {
        return None;
    }
    let more = |long: &[String], short: &[String]| {
        long.starts_with(short)
            && long[short.len()..]
                .iter()
                .all(|word| SAME.contains(&word.as_str()))
    };
    let equal = found.iter().position(|(other, _)| words(other) == name);
    let at = equal.or_else(|| {
        found.iter().position(|(other, _)| {
            let other = words(other);
            !other.is_empty() && (more(&other, &name) || more(&name, &other))
        })
    })?;
    Some(found.swap_remove(at).1)
}

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_default()
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn steam_match(text: &str, name: &str) -> Option<String> {
    let found = json(text);
    let games = list(&found["items"]).iter();
    let games = games.filter_map(|game| {
        let id = game["id"].as_u64()?.to_string();
        Some((game["name"].as_str()?.to_owned(), id))
    });
    matching(name, games.collect())
}

fn steam_address(id: &str) -> String {
    let ask = format!(
        r#"{{"ids":[{{"appid":{id}}}],"context":{{"language":"english","country_code":"US"}},"data_request":{{"include_assets":true}}}}"#
    );
    let ask = encoded(&ask);
    format!("https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json={ask}")
}

fn steam_art(text: &str) -> Art {
    let answer = json(text);
    let assets = &answer["response"]["store_items"][0]["assets"];
    let find = |names: [&str; 2]| {
        let form = assets["asset_url_format"].as_str()?;
        let file = names.iter().find_map(|name| assets[*name].as_str())?;
        let path = form.replace("${FILENAME}", file);
        trusted(format!(
            "https://shared.steamstatic.com/store_item_assets/{path}"
        ))
    };
    Art {
        tall: find(["library_capsule_2x", "library_capsule"]),
        square: None,
        wide: find(["library_hero", "library_hero_2x"]),
    }
}

fn gog_art(text: &str) -> Art {
    let answer = json(text);
    let find = |name: &str| trusted(answer["_links"][name]["href"].as_str()?.to_owned());
    Art {
        tall: find("boxArtImage"),
        square: None,
        wide: find("galaxyBackgroundImage"),
    }
}

fn microsoft_match(text: &str, name: &str) -> Option<String> {
    let found = json(text);
    let games = list(&found["Results"])
        .iter()
        .flat_map(|part| list(&part["Products"]))
        .filter_map(|game| {
            let id = game["ProductId"].as_str()?;
            let plain = id.bytes().all(|byte| byte.is_ascii_alphanumeric());
            plain.then(|| Some((game["Title"].as_str()?.to_owned(), id.to_owned())))?
        });
    matching(name, games.collect())
}

fn microsoft_art(text: &str) -> Art {
    let answer = json(text);
    let pictures = list(&answer["Products"][0]["LocalizedProperties"][0]["Images"]);
    let find = |kinds: &[&str], size: &str| {
        let of = |kind: &&str| {
            let mut all = pictures.iter();
            all.find(|picture| picture["ImagePurpose"].as_str() == Some(kind))
        };
        let path = kinds.iter().find_map(of)?["Uri"].as_str()?;
        trusted(format!("https:{path}?{size}"))
    };
    Art {
        tall: find(&["Poster"], "w=600&h=900"),
        square: find(&["BoxArt"], "w=600&h=600"),
        wide: find(&["SuperHeroArt", "TitledHeroArt"], "w=1920&h=1080"),
    }
}

/// Twitch's own numbers for games that are in no shop we can ask.
fn twitch_cover(source: Source, id: &str) -> Option<String> {
    let number = match (source, id.split('.').next()?) {
        (Source::BattleNet, "wow") => 18122,
        (Source::BattleNet, "hs_beta") => 138_585,
        (Source::BattleNet, "s2") => 490_422,
        (Source::BattleNet, "heroes") => 32959,
        (Source::BattleNet, "diablo3") => 313_558,
        (Source::Riot, "valorant") => 516_575,
        (Source::Riot, "league_of_legends") => 21779,
        (Source::Epic, "Fortnite") => 33214,
        // Rocket League.
        (Source::Epic, "Sugar") => 30921,
        _ => return None,
    };
    Some(format!(
        "https://static-cdn.jtvnw.net/ttv-boxart/{number}-600x800.jpg"
    ))
}

/// JPEG, PNG or WebP, which are what the shops have.
pub fn is_picture(bytes: &[u8]) -> bool {
    let webp = bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP");
    webp || bytes.starts_with(&[0xFF, 0xD8, 0xFF]) || bytes.starts_with(b"\x89PNG")
}

/// Pictures only come from the shops' own servers, whatever an answer says.
fn trusted(url: String) -> Option<String> {
    const SERVERS: &[&str] = &[
        "shared.steamstatic.com",
        "images.gog-statics.com",
        "store-images.s-microsoft.com",
    ];
    let host = url.strip_prefix("https://")?.split('/').next()?;
    SERVERS.contains(&host).then_some(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cover, Start};

    fn game(key: &str, name: &str, source: Source) -> Game {
        Game {
            key: key.into(),
            name: name.into(),
            source,
            folder: String::new(),
            exe: None,
            start: Start::Address(String::new()),
            cover: Cover::None,
            wide: None,
            last_played: None,
            minutes: None,
        }
    }

    const ITEM: &str = r#"{"response":{"store_items":[{"assets":{"asset_url_format":"steam/apps/7/${FILENAME}?t=1","library_capsule":"a/c.jpg","library_hero":"b/h.jpg"}}]}}"#;

    #[test]
    fn a_game_is_not_mistaken_for_another() {
        let pick = |name: &str, found: &[&str]| {
            let found = found
                .iter()
                .map(|one| ((*one).to_owned(), (*one).to_owned()));
            matching(name, found.collect())
        };
        let siege = "Tom Clancy's Rainbow Six® Siege";
        let found = [
            "Tom Clancy’s Rainbow Six Siege - Ultra HD",
            "Tom Clancy’s Rainbow Six Siege X",
        ];
        assert_eq!(pick(siege, &found).as_deref(), Some(found[1]));
        assert_eq!(
            pick("Overwatch", &["Overwatch 2", "Overwatch® PC"]).as_deref(),
            Some("Overwatch® PC")
        );
        assert_eq!(pick("Hades", &["Hades II"]), None);
        assert_eq!(
            pick("World of Warcraft", &["Fantasy World of Warcraft"]),
            None
        );
        assert_eq!(pick("™", &["PC"]), None);
    }

    #[test]
    fn a_game_from_elsewhere_gets_its_cover_from_steam() {
        let asked = std::cell::RefCell::new(Vec::new());
        let art = look_up(&game("ea:1", "The Sims™ 4", Source::Ea), "", |url| {
            asked.borrow_mut().push(url.to_owned());
            let found =
                r#"{"items":[{"name":"The Sims 4 Seasons","id":9},{"name":"The Sims™ 4","id":7}]}"#;
            Some(
                if url.contains("storesearch") {
                    found
                } else {
                    ITEM
                }
                .to_owned(),
            )
        });
        let server = "https://shared.steamstatic.com/store_item_assets/steam/apps/7";
        assert_eq!(art.tall, Some(format!("{server}/a/c.jpg?t=1")));
        assert_eq!(art.wide, Some(format!("{server}/b/h.jpg?t=1")));
        let asked = asked.into_inner();
        assert!(asked[0].contains("term=The%20Sims%204&"), "{asked:?}");
        assert!(asked[1].contains("%22appid%22%3A7%7D"), "{asked:?}");
    }

    #[test]
    fn the_microsoft_store_fills_in_and_strange_servers_do_not() {
        let art = look_up(&game("xbox:f", "Forza", Source::Xbox), "", |url| {
            let found = r#"{"Results":[{"Products":[{"Title":"Forza (PC)","ProductId":"9N"}]}]}"#;
            let about = r#"{"Products":[{"LocalizedProperties":[{"Images":[
                {"ImagePurpose":"Poster","Uri":"//store-images.s-microsoft.com/image/p"},
                {"ImagePurpose":"BoxArt","Uri":"//example.com/image/b"}]}]}]}"#;
            match url {
                url if url.contains("autosuggest") => Some(found.into()),
                url if url.contains("bigIds=9N&") => Some(about.into()),
                _ => None,
            }
        });
        let poster = "https://store-images.s-microsoft.com/image/p?w=600&h=900";
        assert_eq!(art.tall.as_deref(), Some(poster));
        assert_eq!((art.square, art.wide), (None, None));
        let nothing = look_up(&game("own:x", "Mine", Source::Own), "", |_| None);
        assert_eq!(nothing, Art::default());
        assert!(is_picture(&[0xFF, 0xD8, 0xFF, 0xE0]) && !is_picture(b"<Error>"));
    }
}
