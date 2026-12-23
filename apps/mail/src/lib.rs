//! Everything in Mail except its window: accounts, reading a mailbox, sorting
//! it into tabs and turning a letter into safe text.

pub mod html;
pub mod imap;
pub mod letter;
pub mod outlook;
pub mod secrets;
pub mod senders;
pub mod smtp;
pub mod sort;
pub mod worker;
pub mod write;

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Gmail,
    Yahoo,
    Outlook,
    ICloud,
    Other,
}

impl Provider {
    /// `None` when the text is not an email address.
    pub fn of(email: &str) -> Option<Self> {
        let (name, domain) = email.rsplit_once('@')?;
        if name.is_empty()
            || name.contains('@')
            || !domain.contains('.')
            || domain.starts_with('.')
            || domain.ends_with('.')
            || email.contains(|c: char| c.is_whitespace() || c.is_control() || "<>\"/".contains(c))
        {
            return None;
        }
        let domain = domain.to_ascii_lowercase();
        let company = domain.split('.').next().unwrap_or_default();
        Some(match company {
            "gmail" | "googlemail" => Self::Gmail,
            "yahoo" | "ymail" | "rocketmail" | "myyahoo" => Self::Yahoo,
            "outlook" | "hotmail" | "live" | "msn" | "passport" => Self::Outlook,
            _ if ["icloud.com", "me.com", "mac.com"].contains(&domain.as_str()) => Self::ICloud,
            _ => Self::Other,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Gmail => "Gmail",
            Self::Yahoo => "Yahoo",
            Self::Outlook => "Outlook",
            Self::ICloud => "iCloud",
            Self::Other => "Mail",
        }
    }

    /// The incoming server, always over TLS on port 993.
    pub fn server(self, email: &str) -> String {
        match self {
            Self::Gmail => "imap.gmail.com".into(),
            Self::Yahoo => "imap.mail.yahoo.com".into(),
            Self::ICloud => "imap.mail.me.com".into(),
            // It has its own way in: see `outlook`.
            Self::Outlook => String::new(),
            Self::Other => format!("imap.{}", email.rsplit('@').next().unwrap_or_default()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub email: String,
    pub provider: Provider,
    pub server: String,
    /// The outgoing server, when it is not the one that can be guessed.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub smtp: String,
    /// The file name of the user's own picture, next to the accounts file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

impl Account {
    /// The server that takes letters to send.
    pub fn outgoing(&self) -> String {
        if !self.smtp.is_empty() {
            return self.smtp.clone();
        }
        match self.server.strip_prefix("imap.") {
            Some(rest) => format!("smtp.{rest}"),
            None => self.server.clone(),
        }
    }

    /// The most that the files of one letter may weigh, in megabytes. They
    /// grow by a third on the way, and most companies stop at 25 MB.
    pub fn most(&self) -> usize {
        if self.provider == Provider::ICloud {
            14
        } else {
            18
        }
    }

    /// Where the picture is. A name that leads out of the folder is ignored.
    pub fn icon_path(&self, folder: &Path) -> Option<PathBuf> {
        let name = self.icon.as_deref()?;
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
        let safe = name.strip_suffix(".png")?.chars().all(plain);
        safe.then(|| folder.join(name))
    }
}

/// What is saved on disk. Never a password or a token.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub accounts: Vec<Account>,
}

pub fn config_path(roaming: &Path) -> PathBuf {
    roaming.join("LyfeOS/Mail/accounts.json")
}

/// A missing file is an empty list; a broken one is an error, so that it
/// is never overwritten by accident.
pub fn load<T: Default + DeserializeOwned>(path: &Path) -> Result<T, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|error| format!("{} is damaged: {error}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(error) => Err(format!("Could not read {}: {error}", path.display())),
    }
}

pub fn save(what: &impl Serialize, path: &Path) -> Result<(), String> {
    let write = || {
        std::fs::create_dir_all(path.parent().unwrap_or(path))?;
        let new = path.with_extension("json.new");
        std::fs::write(&new, serde_json::to_vec_pretty(what)?)?;
        std::fs::rename(&new, path)
    };
    write().map_err(|error| format!("Could not save {}: {error}", path.display()))
}

impl Config {
    pub fn load(path: &Path) -> Result<Self, String> {
        load(path)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        save(self, path)
    }
}

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mail {
    /// The account's address.
    pub account: String,
    /// The number of the inbox, a dot, and the letter's number in it.
    pub id: String,
    pub from: String,
    /// The sender's address, in small letters.
    pub address: String,
    pub subject: String,
    pub snippet: String,
    /// When it arrived, in Unix seconds.
    pub when: i64,
    pub unread: bool,
    pub tab: sort::Tab,
}

impl Mail {
    /// Newest last. Letters of the same second stay as they came.
    pub fn order(&self) -> (i64, u32) {
        (self.when, self.arrival())
    }

    /// Letters are numbered in the order in which they reached the inbox.
    fn arrival(&self) -> u32 {
        let number = self.id.rsplit('.').next().unwrap_or_default();
        number.parse().unwrap_or(0)
    }

    pub fn matches(&self, words: &str) -> bool {
        let text = format!("{} {} {}", self.from, self.subject, self.snippet).to_lowercase();
        words
            .to_lowercase()
            .split_whitespace()
            .all(|word| text.contains(word))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// The provider said no to the password or token.
    Refused(String),
    Failed(String),
}

impl Problem {
    pub fn text(&self) -> &str {
        match self {
            Self::Refused(text) | Self::Failed(text) => text,
        }
    }
}

pub type Outcome<T> = Result<T, Problem>;

/// How many letters are fetched at a time.
pub const PAGE: usize = 50;

/// One signed-in mailbox. All lists are newest first.
pub trait Mailbox: Send {
    fn newest(&mut self) -> Outcome<Vec<Mail>>;
    /// The page before the letter `id`.
    fn older(&mut self, id: &str) -> Outcome<Vec<Mail>>;
    fn search(&mut self, words: &str) -> Outcome<Vec<Mail>>;
    /// The whole letter as it was sent.
    fn raw(&mut self, id: &str) -> Outcome<Vec<u8>>;
    fn set_read(&mut self, id: &str, read: bool) -> Outcome<()>;
    /// Sends a letter. The text is about something small that went wrong after.
    fn send(&mut self, letter: &write::Outgoing) -> Outcome<Option<String>>;
}

/// Signs in with what Windows Credential Manager keeps for this account.
pub fn connect(
    account: &Account,
    secret: &str,
    keep: impl Fn(&str) -> Result<(), String>,
) -> Outcome<Box<dyn Mailbox>> {
    Ok(match account.provider {
        Provider::Outlook => Box::new(outlook::connect(&account.email, secret, keep)?),
        _ => Box::new(imap::connect(account, secret)?),
    })
}

/// The letter that reached the inbox first. Not the one with the oldest date:
/// an old letter that was moved back into the inbox comes last on the server.
pub fn oldest(list: &[Mail]) -> Option<&Mail> {
    list.iter().min_by_key(|mail| mail.arrival())
}

/// Puts a fresh first page over an older list: letters that left the inbox
/// disappear, older pages stay. `false` when the older pages had to go, because
/// letters may be missing between them and the fresh page.
pub fn refresh(old: &mut Vec<Mail>, fresh: Vec<Mail>) -> bool {
    let touching = old
        .iter()
        .any(|mail| fresh.iter().any(|new| new.id == mail.id));
    let first = oldest(&fresh).map_or(0, Mail::arrival);
    // Less than a page is the whole inbox.
    if touching && fresh.len() >= PAGE {
        old.retain(|mail| mail.arrival() < first);
    } else {
        old.clear();
    }
    old.extend(fresh);
    newest_first(old);
    touching
}

pub fn newest_first(list: &mut [Mail]) {
    list.sort_by_key(|mail| std::cmp::Reverse(mail.order()));
}

/// Short, like a wall calendar: the time today, the day this year.
pub fn short_date<Z: chrono::TimeZone>(when: i64, now: &chrono::DateTime<Z>) -> String {
    use chrono::Datelike;
    let Some(utc) = chrono::DateTime::from_timestamp(when, 0) else {
        return String::new();
    };
    let time = utc.with_timezone(&now.timezone()).naive_local();
    let now = now.naive_local();
    if time.date() == now.date() {
        time.format("%H:%M").to_string()
    } else if time.year() == now.year() {
        time.format("%-d %b").to_string()
    } else {
        time.format("%d/%m/%Y").to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn mail(id: &str, when: i64) -> Mail {
        Mail {
            account: "a@b.fr".into(),
            id: id.into(),
            from: "Léa".into(),
            address: "lea@b.fr".into(),
            subject: "Dîner".into(),
            snippet: "à huit heures".into(),
            when,
            unread: true,
            tab: sort::Tab::Inbox,
        }
    }

    #[test]
    fn addresses_find_their_provider() {
        for (email, expected) in [
            ("a@gmail.com", Some(Provider::Gmail)),
            ("a@yahoo.co.uk", Some(Provider::Yahoo)),
            ("A@Hotmail.fr", Some(Provider::Outlook)),
            ("a@live.fr", Some(Provider::Outlook)),
            ("a@me.com", Some(Provider::ICloud)),
            ("a@me.fr", Some(Provider::Other)),
            ("a@notgmail.com", Some(Provider::Other)),
            ("a@gmail", None),
            ("a@b.fr@gmail.com", None),
            ("gmail.com", None),
            ("a b@gmail.com", None),
            ("a@evil.com/x.gmail.com", None),
        ] {
            assert_eq!(Provider::of(email), expected, "{email}");
        }
    }

    #[test]
    fn refreshing_drops_deleted_mail_and_keeps_older_pages() {
        let mut list: Vec<Mail> = (0..70).map(|n| mail(&n.to_string(), n)).collect();
        // 69 was deleted elsewhere, 70 is new.
        let fresh: Vec<Mail> = (20..69)
            .chain([70])
            .rev()
            .map(|n| mail(&n.to_string(), n))
            .collect();
        refresh(&mut list, fresh);
        assert_eq!(list.len(), 70);
        assert_eq!(list[0].id, "70");
        assert!(list.iter().all(|mail| mail.id != "69"));
        refresh(&mut list, vec![mail("70", 70)]);
        assert_eq!(list.len(), 1);
    }

    /// The PC slept: more mail came than one page holds.
    #[test]
    fn mail_between_two_pages_is_never_skipped() {
        let page = |from: i64| -> Vec<Mail> {
            (from..from + PAGE as i64)
                .map(|n| mail(&format!("9.{n}"), n))
                .collect()
        };
        let mut list = page(1);
        // 51 to 60 are on neither page, so the old page has to be asked again.
        assert!(!refresh(&mut list, page(61)));
        assert_eq!(list.len(), PAGE);
        assert_eq!(oldest(&list).unwrap().id, "9.61");
        let mut same = vec![mail("9.8", 1), mail("9.9", 1)];
        newest_first(&mut same);
        assert_eq!(same[0].id, "9.9");
        assert!(refresh(&mut list, page(70)));
        assert_eq!(list.len(), PAGE + 9);
    }

    /// Moving an old letter into the inbox puts it last on the server.
    #[test]
    fn an_old_letter_that_just_arrived_does_not_hide_the_rest() {
        let mut list: Vec<Mail> = (1..=70)
            .map(|n| mail(&format!("9.{n}"), 1000 + n))
            .collect();
        let mut fresh: Vec<Mail> = (22..=70)
            .map(|n| mail(&format!("9.{n}"), 1000 + n))
            .collect();
        fresh.push(mail("9.71", 5));
        assert!(refresh(&mut list, fresh));
        assert_eq!(list.len(), 71);
        assert_eq!(oldest(&list).unwrap().id, "9.1");
    }

    #[test]
    fn dates_are_short_and_search_ignores_case() {
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-22T09:00:00+01:00").unwrap();
        let at = |text: &str| {
            let when = chrono::DateTime::parse_from_rfc3339(text).unwrap();
            short_date(when.timestamp(), &now)
        };
        assert_eq!(at("2026-12-22T00:30:00+01:00"), "00:30");
        assert_eq!(at("2026-12-21T23:59:00+01:00"), "21 Dec");
        assert_eq!(at("2025-12-22T09:00:00+01:00"), "22/12/2025");
        assert!(mail("1", 1).matches("DÎNER huit"));
        assert!(!mail("1", 1).matches("dîner neuf"));
    }

    #[test]
    fn a_damaged_file_is_not_an_empty_one() {
        let folder = std::env::temp_dir().join(format!("mail-config-{}", std::process::id()));
        let path = config_path(&folder);
        assert_eq!(Config::load(&path), Ok(Config::default()));
        let config = Config {
            accounts: vec![Account {
                email: "a@me.com".into(),
                provider: Provider::ICloud,
                server: "imap.mail.me.com".into(),
                smtp: String::new(),
                icon: Some("icon-1.png".into()),
            }],
        };
        config.save(&path).unwrap();
        assert_eq!(Config::load(&path), Ok(config));
        let old = r#"{"accounts":[{"email":"a@me.com","provider":"icloud","server":"s"}]}"#;
        std::fs::write(&path, old).unwrap();
        let mut account = Config::load(&path).unwrap().accounts.remove(0);
        assert_eq!(account.icon_path(&folder), None);
        account.server = "imap.mail.me.com".into();
        assert_eq!(account.outgoing(), "smtp.mail.me.com");
        account.icon = Some("icon-1.png".into());
        assert_eq!(account.icon_path(&folder), Some(folder.join("icon-1.png")));
        account.icon = Some("../x.png".into());
        assert_eq!(account.icon_path(&folder), None);
        std::fs::write(&path, "{").unwrap();
        assert!(Config::load(&path).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
