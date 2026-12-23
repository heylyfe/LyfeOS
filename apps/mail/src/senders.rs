//! New senders wait in their own tab until the user lets them in. Off until
//! the user turns it on. Only this app's lists change, never the mailbox.

use crate::sort::Tab;
use crate::Mail;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Senders {
    /// When it was turned on, in Unix seconds. `None` is off.
    since: Option<i64>,
    /// Addresses in small letters. None is in both lists.
    let_in: BTreeSet<String>,
    kept_out: BTreeSet<String>,
}

impl Senders {
    pub fn path(accounts: &Path) -> PathBuf {
        accounts.with_file_name("senders.json")
    }

    pub fn is_on(&self) -> bool {
        self.since.is_some()
    }

    /// The decisions stay for the next time.
    pub fn turn(&mut self, on_since: Option<i64>) {
        self.since = on_since;
    }

    /// Whoever wrote before it was turned on is not new. `true` if that says
    /// something about anyone.
    pub fn learn(&mut self, mails: &[Mail]) -> bool {
        let Some(since) = self.since else {
            return false;
        };
        let mut learned = false;
        for mail in mails.iter().filter(|mail| mail.when < since) {
            if !self.kept_out.contains(&mail.address) {
                learned |= self.let_in.insert(mail.address.clone());
            }
        }
        learned
    }

    pub fn decide(&mut self, address: &str, let_in: bool) {
        let (to, from) = if let_in {
            (&mut self.let_in, &mut self.kept_out)
        } else {
            (&mut self.kept_out, &mut self.let_in)
        };
        from.remove(address);
        to.insert(address.to_owned());
    }

    /// The tab that shows this letter, or `None` when its sender is kept out.
    pub fn tab(&self, mail: &Mail) -> Option<Tab> {
        let Some(since) = self.since else {
            return Some(mail.tab);
        };
        if self.kept_out.contains(&mail.address) {
            return None;
        }
        // Codes, receipts and other automatic mail never wait.
        let waits =
            mail.tab == Tab::Inbox && mail.when >= since && !self.let_in.contains(&mail.address);
        Some(if waits { Tab::New } else { mail.tab })
    }

    /// Letters older than this never wait, so there is no need to look there.
    pub fn may_wait(&self, when: i64) -> bool {
        self.since.is_some_and(|since| when >= since)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mail(address: &str, when: i64, tab: Tab) -> Mail {
        Mail {
            address: address.into(),
            tab,
            ..crate::tests::mail("1.1", when)
        }
    }

    #[test]
    fn only_people_who_never_wrote_before_wait() {
        let mut senders = Senders::default();
        let (old, friend) = (
            mail("lea@b.fr", 5, Tab::Inbox),
            mail("lea@b.fr", 20, Tab::Inbox),
        );
        let stranger = mail("new@c.fr", 20, Tab::Inbox);
        let code = mail("no-reply@bank.fr", 20, Tab::Updates);
        assert!(!senders.learn(std::slice::from_ref(&old)));
        assert_eq!(senders.tab(&stranger), Some(Tab::Inbox));

        senders.turn(Some(10));
        let all = [old, friend.clone(), stranger.clone(), code.clone()];
        assert!(senders.learn(&all));
        assert!(!senders.learn(&all));
        assert_eq!(senders.tab(&friend), Some(Tab::Inbox));
        assert_eq!(senders.tab(&stranger), Some(Tab::New));
        assert_eq!(senders.tab(&code), Some(Tab::Updates));
    }

    #[test]
    fn a_decision_can_be_changed_and_survives_off_and_on() {
        let mut senders = Senders::default();
        let stranger = mail("new@c.fr", 20, Tab::Inbox);
        senders.turn(Some(10));
        senders.decide("new@c.fr", false);
        assert_eq!(senders.tab(&stranger), None);
        senders.turn(None);
        assert_eq!(senders.tab(&stranger), Some(Tab::Inbox));
        senders.turn(Some(30));
        senders.learn(std::slice::from_ref(&stranger));
        assert_eq!(senders.tab(&stranger), None);
        senders.decide("new@c.fr", true);
        assert_eq!(senders.tab(&stranger), Some(Tab::Inbox));
        assert!(senders.kept_out.is_empty());
    }

    #[test]
    fn the_file_comes_back_the_same() {
        let folder = std::env::temp_dir().join(format!("lyfeos-senders-{}", std::process::id()));
        let path = Senders::path(&folder.join("accounts.json"));
        assert_eq!(crate::load::<Senders>(&path).unwrap(), Senders::default());
        let mut senders = Senders::default();
        senders.turn(Some(10));
        senders.decide("new@c.fr", false);
        crate::save(&senders, &path).unwrap();
        assert_eq!(crate::load::<Senders>(&path).unwrap(), senders);
        std::fs::write(&path, "{").unwrap();
        assert!(crate::load::<Senders>(&path).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
