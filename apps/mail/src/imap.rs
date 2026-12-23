//! One mailbox over IMAP, always encrypted, using the `imap` crate.

use crate::write::{Outgoing, Ready};
use crate::{
    letter, newest_first, smtp, sort::Tab, Account, Mail, Mailbox, Outcome, Problem, Provider, PAGE,
};
use imap::types::{Fetches, Flag, Name};
use imap::{Error, Session};
use imap_proto::NameAttribute;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(30);
/// Enough text for a preview, without downloading whole letters.
const PREVIEW: usize = 4096;
/// Some companies need a moment to put a sent letter in the Sent folder.
const COPY: Duration = Duration::from_secs(if cfg!(test) { 0 } else { 2 });
/// Larger letters are not downloaded.
const LARGEST: u32 = 50 * 1024 * 1024;

pub struct Imap<T: Read + Write> {
    session: Session<T>,
    gmail: bool,
    /// The server can take text in any language without a pause.
    literal: bool,
    who: Account,
    password: String,
}

fn problem(error: Error) -> Problem {
    Problem::Failed(match error {
        Error::No(no) => format!("The mail server said no: {}", no.information),
        Error::Bad(bad) => format!("The mail server did not understand: {}", bad.information),
        Error::Io(_) | Error::ConnectionLost | Error::Bye(_) => {
            "The connection to the mail server was lost".into()
        }
        other => format!("The mail server gave a strange answer: {other}"),
    })
}

/// Connects and signs in.
pub fn connect(
    account: &Account,
    password: &str,
) -> Outcome<Imap<native_tls::TlsStream<TcpStream>>> {
    let server = account.server.as_str();
    let unreachable = |_| {
        Problem::Failed(format!(
            "Could not reach {server}. Check the internet connection."
        ))
    };
    let mut last = std::io::Error::from(std::io::ErrorKind::NotFound);
    let mut stream = None;
    for address in (server, 993).to_socket_addrs().map_err(unreachable)? {
        match TcpStream::connect_timeout(&address, Duration::from_secs(10)) {
            Ok(connected) => {
                stream = Some(connected);
                break;
            }
            Err(error) => last = error,
        }
    }
    let stream = stream.ok_or(last).map_err(unreachable)?;
    stream.set_read_timeout(Some(WAIT)).map_err(unreachable)?;
    stream.set_write_timeout(Some(WAIT)).map_err(unreachable)?;
    // Commands are short: send them at once.
    stream.set_nodelay(true).map_err(unreachable)?;
    let secure = native_tls::TlsConnector::new()
        .map_err(|error| Problem::Failed(error.to_string()))?
        .connect(server, stream)
        .map_err(|error| {
            Problem::Failed(format!(
                "{server} could not prove who it is, so nothing was sent: {error}"
            ))
        })?;
    let mut client = imap::Client::new(secure);
    client.read_greeting().map_err(problem)?;
    sign_in(client, account, password)
}

fn sign_in<T: Read + Write>(
    mut client: imap::Client<T>,
    account: &Account,
    password: &str,
) -> Outcome<Imap<T>> {
    let mut names = vec![account.email.as_str()];
    if account.provider == Provider::ICloud {
        // Apple usually wants only the part before the @.
        names.insert(0, account.email.split('@').next().unwrap_or_default());
    }
    let mut refused = Problem::Refused(format!(
        "{} did not accept this password",
        account.provider.name()
    ));
    for name in names {
        match client.login(name, password) {
            Ok(mut session) => {
                let literal = session
                    .capabilities()
                    .is_ok_and(|can| can.has_str("LITERAL+") || can.has_str("LITERAL-"));
                return Ok(Imap {
                    session,
                    who: account.clone(),
                    password: password.into(),
                    gmail: account.provider == Provider::Gmail,
                    literal,
                });
            }
            Err((Error::No(no), back)) => {
                // Not about the password: a busy server, or too many apps open.
                if ["UNAVAILABLE", "LIMIT", "INUSE", "SERVERBUG"]
                    .iter()
                    .any(|code| no.to_string().contains(code))
                {
                    refused = problem(Error::No(no));
                }
                client = back;
            }
            Err((error, _)) => return Err(problem(error)),
        }
    }
    Err(refused)
}

impl<T: Read + Write> Imap<T> {
    /// Opens the inbox again, which also counts new letters.
    fn inbox(&mut self) -> Outcome<(u32, u32)> {
        let inbox = self.session.select("INBOX").map_err(problem)?;
        Ok((inbox.exists, inbox.uid_validity.unwrap_or(0)))
    }

    /// The number of a letter, if the server has not renumbered them since.
    fn uid(&mut self, id: &str) -> Outcome<u32> {
        let (_, validity) = self.inbox()?;
        id.split_once('.')
            .filter(|(before, _)| *before == validity.to_string())
            .and_then(|(_, uid)| uid.parse().ok())
            .ok_or_else(|| Problem::Failed("The inbox changed. Refresh it and try again.".into()))
    }

    fn rows(&mut self, set: &str, by_uid: bool, validity: u32) -> Outcome<Vec<Mail>> {
        let wanted = format!(
            "(UID FLAGS INTERNALDATE BODY.PEEK[HEADER.FIELDS ({})] BODY.PEEK[TEXT]<0.{PREVIEW}>)",
            letter::HEADERS
        );
        let fetched = if by_uid {
            self.session.uid_fetch(set, wanted)
        } else {
            self.session.fetch(set, wanted)
        }
        .map_err(problem)?;
        let mut uids = Vec::new();
        let mut list = Vec::new();
        for one in fetched.iter() {
            // The server may add short notes about other letters.
            let (Some(uid), Some(header)) = (one.uid, one.header()) else {
                continue;
            };
            let mut head = header.to_vec();
            head.extend_from_slice(one.text().unwrap_or_default());
            uids.push(uid);
            list.push(letter::row(
                &self.who.email,
                format!("{validity}.{uid}"),
                &head,
                one.internal_date().map_or(0, |date| date.timestamp()),
                !one.flags().contains(&Flag::Seen),
            ));
        }
        if self.gmail && !uids.is_empty() {
            self.gmail_tabs(&uids, &mut list);
        }
        newest_first(&mut list);
        Ok(list)
    }

    /// Gmail already sorted these letters: ask for its answer. Without one,
    /// the tabs worked out here stay.
    fn gmail_tabs(&mut self, uids: &[u32], list: &mut [Mail]) {
        let (first, last) = (uids.iter().min(), uids.iter().max());
        let range = format!("{}:{}", first.unwrap_or(&1), last.unwrap_or(&1));
        let mut tabs = vec![None; list.len()];
        for (tab, words) in [
            (Tab::Updates, "category:updates OR category:forums"),
            (Tab::Promotions, "category:promotions"),
            (Tab::Social, "category:social"),
        ] {
            let query = format!("UID {range} X-GM-RAW \"{words}\"");
            let Ok(found) = self.session.uid_search(query) else {
                return;
            };
            for (place, uid) in tabs.iter_mut().zip(uids) {
                if found.contains(uid) {
                    *place = Some(tab);
                }
            }
        }
        if tabs.iter().any(Option::is_some) {
            for (mail, tab) in list.iter_mut().zip(tabs) {
                mail.tab = tab.unwrap_or(Tab::Inbox);
            }
        }
    }

    /// Puts a sent letter in the Sent folder, unless the company already did.
    fn keep_copy(&mut self, letter: &Ready) -> Outcome<()> {
        let names = self.session.list(None, Some("*")).map_err(problem)?;
        let sent = |name: &&Name| name.attributes().contains(&NameAttribute::Sent);
        let usual = |name: &&Name| {
            let last = name.name().rsplit(['/', '.']).next().unwrap_or_default();
            ["Sent", "Sent Messages", "Sent Items", "Sent Mail"].contains(&last)
        };
        let folder = names.iter().find(sent).or(names.iter().find(usual));
        let folder = folder.map(|name| name.name().to_owned());
        let folder =
            folder.ok_or_else(|| Problem::Failed("The mail server has no such folder".into()))?;
        std::thread::sleep(COPY);
        self.session.examine(&folder).map_err(problem)?;
        let query = format!("HEADER Message-ID \"<{}>\"", letter.id);
        if self.session.uid_search(query).map_err(problem)?.is_empty() {
            let mut copy = self.session.append(&folder, &letter.bytes);
            copy.flag(Flag::Seen).finish().map_err(problem)?;
        }
        Ok(())
    }

    fn one(&mut self, uid: u32, wanted: &str) -> Outcome<Fetches> {
        let fetched = self.session.uid_fetch(uid.to_string(), wanted);
        let fetched = fetched.map_err(problem)?;
        if fetched.iter().any(|one| one.uid == Some(uid)) {
            Ok(fetched)
        } else {
            Err(Problem::Failed(
                "This letter is no longer in the inbox".into(),
            ))
        }
    }
}

impl<T: Read + Write + Send> Mailbox for Imap<T> {
    fn newest(&mut self) -> Outcome<Vec<Mail>> {
        let (count, validity) = self.inbox()?;
        if count == 0 {
            return Ok(Vec::new());
        }
        let first = count.saturating_sub(PAGE as u32 - 1).max(1);
        self.rows(&format!("{first}:{count}"), false, validity)
    }

    fn older(&mut self, id: &str) -> Outcome<Vec<Mail>> {
        let uid = self.uid(id)?;
        let place = self.one(uid, "(UID)")?;
        let place = place
            .iter()
            .find(|one| one.uid == Some(uid))
            .map_or(1, |one| one.message);
        if place <= 1 {
            return Ok(Vec::new());
        }
        let first = place.saturating_sub(PAGE as u32).max(1);
        let validity = id.split('.').next().and_then(|text| text.parse().ok());
        self.rows(
            &format!("{first}:{}", place - 1),
            false,
            validity.unwrap_or(0),
        )
    }

    fn search(&mut self, words: &str) -> Outcome<Vec<Mail>> {
        let (_, validity) = self.inbox()?;
        let words = crate::html::one_line(words);
        let kind = if self.gmail { "X-GM-RAW" } else { "TEXT" };
        let query = if words.is_ascii() {
            let quoted = words.replace('\\', "\\\\").replace('"', "\\\"");
            format!("{kind} \"{quoted}\"")
        } else if self.literal {
            format!("CHARSET UTF-8 {kind} {{{}+}}\r\n{words}", words.len())
        } else {
            // Not in the standard, but most servers take it.
            let quoted = words.replace('\\', "\\\\").replace('"', "\\\"");
            format!("CHARSET UTF-8 {kind} \"{quoted}\"")
        };
        let found = self.session.uid_search(query).map_err(problem)?;
        let mut found: Vec<u32> = found.into_iter().collect();
        found.sort_unstable_by(|a, b| b.cmp(a));
        found.truncate(PAGE);
        if found.is_empty() {
            return Ok(Vec::new());
        }
        let set: Vec<String> = found.iter().map(u32::to_string).collect();
        self.rows(&set.join(","), true, validity)
    }

    fn raw(&mut self, id: &str) -> Outcome<Vec<u8>> {
        let uid = self.uid(id)?;
        let size = self.one(uid, "(UID RFC822.SIZE)")?;
        if size.iter().any(|one| one.size > Some(LARGEST)) {
            return Err(Problem::Failed(
                "This letter is larger than 50 MB. Open it on the website.".into(),
            ));
        }
        let letter = self.one(uid, "(UID BODY.PEEK[])")?;
        let body = letter.iter().find_map(|one| one.body());
        body.map(<[u8]>::to_vec)
            .ok_or_else(|| Problem::Failed("The mail server sent an empty letter".into()))
    }

    fn set_read(&mut self, id: &str, read: bool) -> Outcome<()> {
        let uid = self.uid(id)?;
        let change = if read {
            "+FLAGS.SILENT (\\Seen)"
        } else {
            "-FLAGS.SILENT (\\Seen)"
        };
        self.session
            .uid_store(uid.to_string(), change)
            .map(|_| ())
            .map_err(problem)
    }

    fn send(&mut self, letter: &Outgoing) -> Outcome<Option<String>> {
        let letter = letter.ready(true)?;
        smtp::send(&self.who, &self.password, &letter)?;
        if self.gmail {
            return Ok(None); // Gmail always keeps a copy.
        }
        let copy = self.keep_copy(&letter).err();
        Ok(copy
            .map(|problem| format!("Sent, but not kept in your Sent folder: {}", problem.text())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// Answers each command with the next scripted reply.
    struct Script {
        replies: Vec<&'static str>,
        ready: Vec<u8>,
        sent: Arc<Mutex<String>>,
    }

    impl Read for Script {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            let count = buffer.len().min(self.ready.len());
            buffer[..count].copy_from_slice(&self.ready[..count]);
            self.ready.drain(..count);
            Ok(count)
        }
    }

    impl Write for Script {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            let mut sent = self.sent.lock().unwrap();
            let start = sent.len();
            sent.push_str(&String::from_utf8_lossy(bytes));
            let line = sent[start..].to_owned();
            if let Some(tag) = line.split(' ').next().filter(|tag| tag.starts_with('a')) {
                let reply = self.replies.remove(0).replace("TAG", tag);
                self.ready.extend(reply.replace('\n', "\r\n").as_bytes());
            }
            Ok(bytes.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn account(email: &str) -> Account {
        let provider = Provider::of(email).unwrap();
        Account {
            email: email.into(),
            provider,
            server: provider.server(email),
            smtp: String::new(),
            icon: None,
        }
    }

    fn open(email: &str, replies: &[&'static str]) -> (Outcome<Imap<Script>>, Arc<Mutex<String>>) {
        let sent = Arc::new(Mutex::new(String::new()));
        let script = Script {
            replies: replies.to_vec(),
            ready: b"* OK hello\r\n".to_vec(),
            sent: sent.clone(),
        };
        let mut client = imap::Client::new(script);
        client.read_greeting().unwrap();
        (sign_in(client, &account(email), "pa\"ss"), sent)
    }

    const IN: &str = "TAG OK in\n";
    const CAN: &str = "* CAPABILITY IMAP4rev1 LITERAL-\nTAG OK\n";
    const SELECT: &str = "* 3 EXISTS\n* OK [UIDVALIDITY 9] ok\nTAG OK [READ-WRITE] ok\n";
    const ROWS: &str = "* 2 FETCH (UID 20 FLAGS (\\Seen) INTERNALDATE \"21-Dec-2026 10:00:00 +0000\" \
BODY[HEADER.FIELDS (FROM SUBJECT)] {43}\nFrom: Bo <bo@ex.fr>\nSubject: Your code\n\n BODY[TEXT]<0> {4}\n1234)\n\
* 3 FETCH (UID 31 FLAGS () INTERNALDATE \"22-Dec-2026 10:00:00 +0100\" \
BODY[HEADER.FIELDS (FROM SUBJECT)] {35}\nFrom: lea@ex.fr\nSubject: Hello\n\n BODY[TEXT]<0> {2}\nHi)\n\
* 1 FETCH (FLAGS (\\Seen))\nTAG OK done\n";

    #[test]
    fn a_page_is_read_newest_first_and_gmail_picks_the_tabs() {
        let (opened, sent) = open(
            "marie@gmail.com",
            &[
                IN,
                CAN,
                SELECT,
                ROWS,
                "* SEARCH 20\nTAG OK\n",
                "* SEARCH\nTAG OK\n",
                "* SEARCH\nTAG OK\n",
            ],
        );
        let list = opened.unwrap().newest().unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!((list[0].from.as_str(), list[0].unread), ("lea@ex.fr", true));
        assert_eq!(
            (list[0].id.as_str(), list[0].snippet.as_str()),
            ("9.31", "Hi")
        );
        assert_eq!((list[1].tab, list[0].tab), (Tab::Updates, Tab::Inbox));
        let sent = sent.lock().unwrap();
        assert!(
            sent.contains("LOGIN \"marie@gmail.com\" \"pa\\\"ss\""),
            "{sent}"
        );
        assert!(sent.contains("FETCH 1:3 "), "{sent}");
        assert!(
            sent.contains("UID 20:31 X-GM-RAW \"category:promotions\""),
            "{sent}"
        );
        assert!(!sent.contains("BODY["), "looking must not mark as read");
    }

    #[test]
    fn icloud_tries_the_short_name_then_the_whole_address() {
        let (opened, sent) = open("marie@me.com", &["TAG NO no\n", IN, CAN]);
        assert!(opened.is_ok());
        let sent = sent.lock().unwrap();
        assert!(sent.contains("\"marie\"") && sent.contains("\"marie@me.com\""));
    }

    #[test]
    fn a_wrong_password_is_told_apart_from_a_busy_server() {
        let refused = open("a@yahoo.fr", &["TAG NO [AUTHENTICATIONFAILED] no\n"]).0;
        assert!(matches!(refused, Err(Problem::Refused(_))));
        let busy = open("a@yahoo.fr", &["TAG NO [UNAVAILABLE] later\n"]).0;
        assert!(matches!(busy, Err(Problem::Failed(_))));
    }

    #[test]
    fn a_search_cannot_smuggle_in_a_command() {
        let (opened, sent) = open(
            "a@yahoo.fr",
            &[
                IN,
                CAN,
                SELECT,
                "* SEARCH\nTAG OK\n",
                SELECT,
                "* SEARCH\nTAG OK\n",
            ],
        );
        let mut mailbox = opened.unwrap();
        mailbox.search("x\"\r\na9 DELETE INBOX").unwrap();
        mailbox.search("dîner").unwrap();
        let sent = sent.lock().unwrap();
        assert!(
            sent.contains("TEXT \"x\\\" a9 DELETE INBOX\"\r\n"),
            "{sent}"
        );
        assert!(
            sent.contains("CHARSET UTF-8 TEXT {6+}\r\ndîner\r\n"),
            "{sent}"
        );
    }

    #[test]
    fn a_sent_letter_is_kept_once() {
        let folders = "* LIST (\\HasNoChildren) \"/\" INBOX\n\
* LIST (\\Sent) \"/\" \"Sent Messages\"\nTAG OK\n";
        let letter = crate::write::tests::outgoing().ready(true).unwrap();
        for (found, copies) in [("* SEARCH\nTAG OK\n", 1), ("* SEARCH 4\nTAG OK\n", 0)] {
            let append = "+ go\nTAG OK\n";
            let (opened, sent) = open("a@me.com", &[IN, CAN, folders, SELECT, found, append]);
            opened.unwrap().keep_copy(&letter).unwrap();
            let sent = sent.lock().unwrap();
            assert!(sent.contains("EXAMINE \"Sent Messages\""), "{sent}");
            assert!(sent.contains(&letter.id), "{sent}");
            let copy = "APPEND \"Sent Messages\" (\\Seen)";
            assert_eq!(sent.matches(copy).count(), copies, "{sent}");
        }
    }

    #[test]
    fn a_renumbered_inbox_never_opens_the_wrong_letter() {
        let mut mailbox = open("a@yahoo.fr", &[IN, CAN, SELECT]).0.unwrap();
        assert!(mailbox.raw("8.31").is_err());
    }
}
