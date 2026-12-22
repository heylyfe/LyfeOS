//! PAUSED, not a working app: only sorting and safe letter reading exist so far.
//! Meant to become everything in Mail except its window: accounts, sign-in, reading a mailbox,
//! sorting it into tabs and turning a letter into safe text.

pub mod html;
pub mod letter;
pub mod sort;

use serde::{Deserialize, Serialize};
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
            // Read through Microsoft Graph, which needs no IMAP switch.
            Self::Outlook => String::new(),
            Self::Other => format!("imap.{}", email.rsplit('@').next().unwrap_or_default()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SignIn {
    /// A password made for this app on the provider's own page.
    Password,
    /// The provider's page in the person's browser.
    Browser,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub email: String,
    pub provider: Provider,
    pub sign_in: SignIn,
    pub server: String,
}

/// What is saved on disk. Never a password or a token.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub accounts: Vec<Account>,
    /// The public ID of the owner's Microsoft app registration.
    #[serde(default)]
    pub microsoft_app: String,
}

pub fn config_path(roaming: &Path) -> PathBuf {
    roaming.join("LyfeOS/Mail/accounts.json")
}

impl Config {
    /// A missing file is an empty list; a broken one is an error, so that it
    /// is never overwritten by accident.
    pub fn load(path: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|error| format!("{} is damaged: {error}", path.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("Could not read {}: {error}", path.display())),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let write = || {
            std::fs::create_dir_all(path.parent().unwrap_or(path))?;
            let new = path.with_extension("json.new");
            std::fs::write(&new, serde_json::to_vec_pretty(self)?)?;
            std::fs::rename(&new, path)
        };
        write().map_err(|error| format!("Could not save {}: {error}", path.display()))
    }
}

/// One row of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mail {
    /// The account's address.
    pub account: String,
    pub id: String,
    pub from: String,
    pub subject: String,
    pub snippet: String,
    /// When it arrived, in Unix seconds.
    pub when: i64,
    pub unread: bool,
    pub tab: sort::Tab,
}

impl Mail {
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
    /// The page before the letter `id`, which arrived at `when`.
    fn older(&mut self, id: &str, when: i64) -> Outcome<Vec<Mail>>;
    fn search(&mut self, words: &str) -> Outcome<Vec<Mail>>;
    /// The whole letter as it was sent.
    fn raw(&mut self, id: &str) -> Outcome<Vec<u8>>;
    fn set_read(&mut self, id: &str, read: bool) -> Outcome<()>;
}

/// Puts a fresh first page over an older list: letters that left the inbox
/// disappear, older pages stay.
pub fn refresh(old: &mut Vec<Mail>, fresh: Vec<Mail>) {
    let oldest = if fresh.len() < PAGE {
        i64::MIN // The whole inbox fits in one page.
    } else {
        fresh.iter().map(|mail| mail.when).min().unwrap_or(i64::MIN)
    };
    old.retain(|mail| mail.when <= oldest && fresh.iter().all(|new| new.id != mail.id));
    if fresh.len() < PAGE {
        old.clear();
    }
    old.extend(fresh);
    newest_first(old);
}

pub fn newest_first(list: &mut [Mail]) {
    list.sort_by_key(|mail| std::cmp::Reverse(mail.when));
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
                sign_in: SignIn::Password,
                server: "imap.mail.me.com".into(),
            }],
            microsoft_app: String::new(),
        };
        config.save(&path).unwrap();
        assert_eq!(Config::load(&path), Ok(config));
        std::fs::write(&path, "{").unwrap();
        assert!(Config::load(&path).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
