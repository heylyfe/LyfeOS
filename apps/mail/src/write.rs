//! A letter to send: who it is for, and its text as it goes over the wire.

use crate::html::one_line;
use crate::letter::{Attachment, Letter};
use crate::{Outcome, Problem};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use lettre::address::Envelope;
use lettre::message::header::ContentType;
use lettre::message::{Attachment as Part, Mailbox, MultiPart, SinglePart};
use lettre::{Address, Message};

/// Longer letters are only quoted from the start.
const QUOTED: usize = 20_000;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outgoing {
    pub from: String,
    /// As typed: addresses with commas between them.
    pub to: String,
    pub cc: String,
    pub subject: String,
    pub body: String,
    pub files: Vec<Attachment>,
    /// The ids of the letters before this one, the newest last.
    pub thread: Vec<String>,
}

/// Ready for the server.
pub struct Ready {
    pub envelope: Envelope,
    pub bytes: Vec<u8>,
    /// Without its < and >.
    pub id: String,
}

fn failed(error: impl std::fmt::Display) -> Problem {
    Problem::Failed(format!("This letter could not be made: {error}"))
}

/// Characters that nobody can guess.
pub fn random() -> Outcome<String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(failed)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// Reads "Léa <lea@example.fr>, paul@example.org". The error is for the user.
pub fn people(typed: &str) -> Result<Vec<Mailbox>, String> {
    let mut quoted = false;
    let parts = typed.split(|c: char| {
        quoted ^= c == '"';
        !quoted && [',', ';', '\n'].contains(&c)
    });
    let person = |part: &str| {
        let (name, address) = match part
            .strip_suffix('>')
            .and_then(|part| part.rsplit_once('<'))
        {
            Some((name, address)) => (name.trim().trim_matches('"').trim(), address.trim()),
            None => ("", part),
        };
        let address: Address = address
            .parse()
            .map_err(|_| format!("“{part}” is not a full address"))?;
        let name = (!name.is_empty()).then(|| name.to_owned());
        Ok(Mailbox::new(name, address))
    };
    parts
        .map(one_line)
        .filter(|part| !part.is_empty())
        .map(|part| person(&part))
        .collect()
}

/// The way `people` reads it.
fn typed((name, address): &(String, String)) -> String {
    let name = name.replace(['"', '<', '>'], "");
    if name.is_empty() || name == *address {
        address.clone()
    } else if name.contains([',', ';']) {
        format!("\"{name}\" <{address}>")
    } else {
        format!("{name} <{address}>")
    }
}

fn kind(name: &str) -> &'static str {
    let end = name.rsplit('.').next().unwrap_or_default();
    match end.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "mp4" => "video/mp4",
        "pdf" => "application/pdf",
        _ => "application/octet-stream",
    }
}

impl Attachment {
    /// What sort of file it is, from its name.
    pub fn kind(&self) -> &'static str {
        kind(&self.name)
    }
}

impl Outgoing {
    /// An answer to `letter`, which came to `account`. `when` is for people.
    pub fn reply(account: &str, letter: &Letter, when: &str, all: bool) -> Self {
        let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
        let others = letter.others.iter().filter(|(_, address)| {
            let asked = letter.reply_to.iter().any(|(_, to)| same(to, address));
            all && !same(address, account) && !asked
        });
        let join = |list: Vec<String>| list.join(", ");
        let subject = if letter.subject.to_lowercase().starts_with("re:") {
            letter.subject.clone()
        } else {
            format!("Re: {}", letter.subject)
        };
        let mut body = format!("\n\nOn {when}, {} wrote:\n", letter.from);
        let text: String = letter.body.text().chars().take(QUOTED).collect();
        for line in text.trim().lines() {
            body.push_str(if line.starts_with('>') { ">" } else { "> " });
            body.push_str(line);
            body.push('\n');
        }
        Self {
            from: account.into(),
            to: join(letter.reply_to.iter().map(typed).collect()),
            cc: join(others.map(typed).collect()),
            subject,
            body,
            files: Vec::new(),
            thread: letter.thread.clone(),
        }
    }

    /// `with_files` is false when the files travel on their own.
    pub fn ready(&self, with_files: bool) -> Outcome<Ready> {
        let from: Address = self.from.parse().map_err(failed)?;
        let id = format!("{}@{}", random()?, from.domain());
        let mut message = Message::builder()
            .from(Mailbox::new(None, from))
            .subject(one_line(&self.subject))
            .message_id(Some(format!("<{id}>")))
            .date_now();
        for person in people(&self.to).map_err(Problem::Failed)? {
            message = message.to(person);
        }
        for person in people(&self.cc).map_err(Problem::Failed)? {
            message = message.cc(person);
        }
        if let Some(last) = self.thread.last() {
            let all: Vec<String> = self.thread.iter().map(|id| format!("<{id}>")).collect();
            message = message
                .in_reply_to(format!("<{last}>"))
                .references(all.join(" "));
        }
        let text = SinglePart::plain(self.body.clone());
        let message = if with_files && !self.files.is_empty() {
            let mut parts = MultiPart::mixed().singlepart(text);
            for file in &self.files {
                let kind = ContentType::parse(file.kind()).map_err(failed)?;
                let part = Part::new(file.name.clone()).body(file.bytes.clone(), kind);
                parts = parts.singlepart(part);
            }
            message.multipart(parts)
        } else {
            message.singlepart(text)
        }
        .map_err(failed)?;
        Ok(Ready {
            envelope: message.envelope().clone(),
            bytes: message.formatted(),
            id,
        })
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::letter;

    pub fn outgoing() -> Outgoing {
        Outgoing {
            from: "marie@example.fr".into(),
            to: "Léa <lea@example.fr>; \"Garnier, Paul\" <paul@example.org>".into(),
            cc: "noe@example.org".into(),
            subject: "Dîner\r\nBcc: spy@example.org".into(),
            body: "À huit heures.\r\n.\r\nMarie".into(),
            files: vec![Attachment {
                name: "menu été.pdf".into(),
                bytes: vec![0, 1, 2, 255],
            }],
            thread: vec!["one@x".into(), "two@x".into()],
        }
    }

    #[test]
    fn a_sent_letter_reads_back_the_same() {
        let ready = outgoing().ready(true).unwrap();
        let to: Vec<String> = ready
            .envelope
            .to()
            .iter()
            .map(|to| to.to_string())
            .collect();
        // The line break in the subject did not add a reader.
        assert_eq!(
            to,
            ["lea@example.fr", "paul@example.org", "noe@example.org"]
        );
        let raw = String::from_utf8(ready.bytes.clone()).unwrap();
        assert!(raw.contains("In-Reply-To: <two@x>"), "{raw}");
        assert!(raw.contains("References: <one@x> <two@x>"), "{raw}");
        assert!(!raw.contains("\nBcc:"), "{raw}");
        let back = letter::open(&ready.bytes);
        assert_eq!(back.subject, "Dîner Bcc: spy@example.org");
        assert_eq!(back.body.text().trim(), "À huit heures.\n.\nMarie");
        assert_eq!(back.attachments, outgoing().files);
        assert_eq!(back.others.len(), 3);
        assert_eq!(back.others[1].0, "Garnier, Paul");
        assert_eq!(back.thread, ["one@x", "two@x", ready.id.as_str()]);
        assert!(letter::open(&outgoing().ready(false).unwrap().bytes)
            .attachments
            .is_empty());
    }

    #[test]
    fn people_are_read_as_typed() {
        assert_eq!(people(" , ").unwrap(), []);
        assert_eq!(
            people("Dr. Benali <a@b.fr>").unwrap()[0].name.as_deref(),
            Some("Dr. Benali")
        );
        assert!(people("lea@example.fr, paul").unwrap_err().contains("paul"));
        assert!(people("a@b.fr c@d.fr").is_err());
    }

    #[test]
    fn a_reply_goes_to_the_right_people() {
        let raw = "From: Shop <robot@shop.fr>\r\nReply-To: Help <help@shop.fr>\r\n\
To: Marie@example.fr, Bo <bo@ex.fr>\r\nCc: help@shop.fr\r\nMessage-ID: <9@shop.fr>\r\n\
Subject: Re: Your bag\r\n\r\nIs it blue?\r\n> maybe\r\n";
        let letter = letter::open(raw.as_bytes());
        let one = Outgoing::reply("marie@example.fr", &letter, "1 May", false);
        assert_eq!(
            (one.to.as_str(), one.cc.as_str()),
            ("Help <help@shop.fr>", "")
        );
        assert_eq!(one.subject, "Re: Your bag");
        assert_eq!(one.thread, ["9@shop.fr"]);
        assert_eq!(
            one.body,
            "\n\nOn 1 May, Shop <robot@shop.fr> wrote:\n> Is it blue?\n>> maybe\n"
        );
        let all = Outgoing::reply("marie@example.fr", &letter, "1 May", true);
        assert_eq!(all.cc, "Bo <bo@ex.fr>");
    }
}
