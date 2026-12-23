//! One opened letter, and what a row of the list shows of it.

use crate::html::{self, Rich};
use crate::{sort, Mail};
use mail_parser::{
    Address, HeaderValue, Message, MessageParser, MessagePart, MimeHeaders, PartType,
};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Longer letters are cut: this is far more than anyone reads.
const LONGEST: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub name: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Letter {
    pub subject: String,
    /// The name and always the real address too.
    pub from: String,
    pub to: String,
    pub body: Rich,
    pub attachments: Vec<Attachment>,
    /// Names and addresses: who wants the answer, and who else got it.
    pub reply_to: Vec<(String, String)>,
    pub others: Vec<(String, String)>,
    /// The ids of the letters before this one, and then its own.
    pub thread: Vec<String>,
}

fn sender<'a>(message: &'a Message) -> (&'a str, &'a str) {
    let from = message.from().and_then(Address::first);
    (
        from.and_then(|from| from.name()).unwrap_or_default(),
        from.and_then(|from| from.address()).unwrap_or_default(),
    )
}

fn people(address: Option<&Address>) -> String {
    let mut names: Vec<String> = address
        .into_iter()
        .flat_map(|address| address.iter())
        .filter_map(|person| person.address())
        .map(html::one_line)
        .collect();
    if names.len() > 5 {
        let more = names.len() - 4;
        names.truncate(4);
        names.push(format!("{more} more"));
    }
    names.join(", ")
}

fn persons(address: Option<&Address>) -> Vec<(String, String)> {
    let all = address.into_iter().flat_map(|address| address.iter());
    all.filter_map(|person| {
        let name = html::one_line(person.name().unwrap_or_default());
        Some((name, html::one_line(person.address()?)))
    })
    .collect()
}

fn thread(message: &Message) -> Vec<String> {
    let mut ids: Vec<&str> = match message.references() {
        HeaderValue::Text(id) => vec![id],
        HeaderValue::TextList(ids) => ids.iter().map(|id| id.as_ref()).collect(),
        _ => Vec::new(),
    };
    ids.extend(message.message_id());
    // The first one and the newest are enough to keep a long talk together.
    if ids.len() > 20 {
        ids.drain(1..ids.len() - 19);
    }
    let safe =
        |id: &&str| !id.contains(|c: char| c.is_whitespace() || c.is_control() || "<>".contains(c));
    ids.into_iter().filter(safe).map(str::to_owned).collect()
}

fn subject(message: &Message) -> String {
    let subject = html::one_line(message.subject().unwrap_or_default());
    if subject.is_empty() {
        "(no subject)".into()
    } else {
        subject
    }
}

fn body(message: &Message) -> Rich {
    let mut body = Rich::default();
    let mut room = LONGEST;
    let mut cut = |text: &str| {
        let mut end = text.len().min(room);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        room -= end;
        text[..end].to_owned()
    };
    // Several parts when there is a photo between the words. For a letter that
    // comes in two versions, these are only the parts of the richer one. When
    // only the start of it is here, that one may not have come yet.
    let mut parts: Vec<_> = message.html_bodies().collect();
    if parts.is_empty() {
        parts = message.text_bodies().collect();
    }
    for part in parts {
        match &part.body {
            PartType::Html(text) => body.join(html::read(&cut(text))),
            PartType::Text(text) => body.join(html::plain(&cut(text))),
            _ => {}
        }
    }
    body
}

/// A small picture that the letter's text shows, like the logo of a shop. A
/// large one is a photo that somebody sent, which is worth saving.
fn decoration(message: &Message, part: &MessagePart) -> bool {
    let Some(id) = part.content_id().filter(|id| !id.is_empty()) else {
        return false;
    };
    if part.len() > 50 * 1024 {
        return false;
    }
    let shown = format!("cid:{id}");
    message
        .html_bodies()
        .any(|body| matches!(&body.body, PartType::Html(text) if text.contains(&shown)))
}

/// `head` is the start of a letter: its headers and the first part of its text.
pub fn row(account: &str, id: String, head: &[u8], when: i64, unread: bool) -> Mail {
    let Some(message) = MessageParser::default().parse(head) else {
        return Mail {
            account: account.into(),
            id,
            from: "(no sender)".into(),
            address: String::new(),
            subject: "(no subject)".into(),
            snippet: String::new(),
            when,
            unread,
            tab: sort::Tab::Inbox,
        };
    };
    let message = &message;
    let (name, address) = sender(message);
    let name = html::one_line(if name.trim().is_empty() {
        address
    } else {
        name
    });
    let snippet = html::one_line(&body(message).text());
    Mail {
        account: account.into(),
        id,
        from: if name.is_empty() {
            "(no sender)".into()
        } else {
            name
        },
        address: html::one_line(address).to_lowercase(),
        subject: subject(message),
        snippet: snippet.chars().take(200).collect(),
        when,
        unread,
        tab: sort::tab(message, address),
    }
}

/// A name that is safe to save under on Windows.
pub fn file_name(name: &str) -> String {
    let name = html::one_line(name);
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let name: String = name
        .chars()
        .map(|c| if "<>:\"|?*".contains(c) { '_' } else { c })
        .collect();
    let name = name.trim_matches([' ', '.']);
    let (stem, end) = name.rsplit_once('.').unwrap_or((name, ""));
    let end: String = end.chars().take(16).collect();
    let stem: String = stem.chars().take(100).collect();
    let first = stem
        .split('.')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&first.as_str())
        || (first.chars().count() == 4 && (first.starts_with("COM") || first.starts_with("LPT")));
    let stem = match (stem.is_empty(), device) {
        (true, _) => "attachment".into(),
        (_, true) => format!("_{stem}"),
        _ => stem,
    };
    if end.is_empty() {
        stem
    } else {
        format!("{stem}.{end}")
    }
}

pub fn open(raw: &[u8]) -> Letter {
    let Some(message) = MessageParser::default().parse(raw) else {
        return Letter::default();
    };
    let (name, address) = sender(&message);
    let (name, address) = (html::one_line(name), html::one_line(address));
    let attachments = message
        .attachments()
        .filter(|part| {
            part.content_disposition()
                .is_some_and(|value| value.is_attachment())
                || !decoration(&message, part)
        })
        .filter_map(|part| {
            let bytes = match &part.body {
                PartType::Text(text) | PartType::Html(text) => text.as_bytes().to_vec(),
                PartType::Binary(bytes) | PartType::InlineBinary(bytes) => bytes.to_vec(),
                PartType::Message(inner) => inner.raw_message().to_vec(),
                PartType::Multipart(_) => return None,
            };
            Some(Attachment {
                name: file_name(part.attachment_name().unwrap_or("attachment")),
                bytes,
            })
        })
        .collect();
    Letter {
        subject: subject(&message),
        from: if name.is_empty() || name == address {
            address
        } else {
            format!("{name} <{address}>")
        },
        to: people(message.to()),
        body: body(&message),
        attachments,
        reply_to: persons(message.reply_to().or(message.from())),
        others: persons(message.to())
            .into_iter()
            .chain(persons(message.cc()))
            .collect(),
        thread: thread(&message),
    }
}

/// Saves next to what is already in `folder`, never over it, and marks the
/// file as coming from the internet so that Windows checks it when opened.
pub fn save(attachment: &Attachment, folder: &Path) -> Result<PathBuf, String> {
    let (stem, end) = match attachment.name.rsplit_once('.') {
        Some((stem, end)) => (stem, format!(".{end}")),
        None => (attachment.name.as_str(), String::new()),
    };
    let cannot = |error: std::io::Error| format!("Could not save {}: {error}", attachment.name);
    for number in 1..1000 {
        let name = if number == 1 {
            attachment.name.clone()
        } else {
            format!("{stem} ({number}){end}")
        };
        let path = folder.join(name);
        let mut file = match std::fs::File::create_new(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(cannot(error)),
        };
        #[cfg(windows)]
        {
            let mut mark = path.clone().into_os_string();
            mark.push(":Zone.Identifier");
            // Drives without this feature, such as FAT sticks, cannot be marked.
            let _ = std::fs::write(mark, "[ZoneTransfer]\r\nZoneId=3\r\n");
        }
        file.write_all(&attachment.bytes).map_err(cannot)?;
        return Ok(path);
    }
    Err(format!(
        "{} is already there too many times",
        attachment.name
    ))
}

/// Headers that a row needs.
pub const HEADERS: &str = "FROM SUBJECT MIME-VERSION CONTENT-TYPE CONTENT-TRANSFER-ENCODING \
LIST-ID LIST-POST LIST-UNSUBSCRIBE PRECEDENCE AUTO-SUBMITTED";

#[cfg(test)]
mod tests {
    use super::*;

    const LETTER: &str = "From: =?UTF-8?Q?L=C3=A9a?= <lea@example.fr>\r\nTo: marie@example.fr\r\n\
Subject: =?iso-8859-1?Q?D=EEner?=\r\nMIME-Version: 1.0\r\n\
Content-Type: multipart/mixed; boundary=\"x\"\r\n\r\n--x\r\n\
Content-Type: multipart/alternative; boundary=\"y\"\r\n\r\n--y\r\n\
Content-Type: text/plain; charset=utf-8\r\n\r\nplain\r\n--y\r\n\
Content-Type: text/html; charset=utf-8\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n\
<p>=C3=80 <b>huit</b> heures</p><script>x</script>\r\n--y--\r\n--x\r\n\
Content-Type: application/pdf\r\nContent-Disposition: attachment; filename=\"..\\\\..\\\\me:nu.pdf\"\r\n\
Content-Transfer-Encoding: base64\r\n\r\naGVsbG8=\r\n--x--\r\n";

    #[test]
    fn a_letter_opens_as_safe_text_with_its_files() {
        let letter = open(LETTER.as_bytes());
        assert_eq!(letter.subject, "Dîner");
        assert_eq!(letter.from, "Léa <lea@example.fr>");
        assert_eq!(letter.to, "marie@example.fr");
        assert_eq!(letter.body.text(), "À huit heures");
        assert_eq!(letter.attachments.len(), 1);
        assert_eq!(letter.attachments[0].name, "me_nu.pdf");
        assert_eq!(letter.attachments[0].bytes, b"hello");
    }

    /// iPhones send words, a photo and more words as three parts.
    #[test]
    fn words_after_a_photo_and_the_photo_are_not_lost() {
        let phone = "From: a@me.com\r\nMIME-Version: 1.0\r\n\
Content-Type: multipart/mixed; boundary=x\r\n\r\n--x\r\n\
Content-Type: text/plain\r\n\r\nBefore https://a.fr\r\n--x\r\n\
Content-Type: image/jpeg; name=IMG_1.jpg\r\nContent-Disposition: inline; filename=IMG_1.jpg\r\n\
Content-Transfer-Encoding: base64\r\n\r\naGVsbG8=\r\n--x\r\n\
Content-Type: text/plain\r\n\r\nAfter https://b.fr\r\n--x--\r\n";
        let letter = open(phone.as_bytes());
        assert_eq!(
            letter.body.text(),
            "Before https://a.fr\n\nAfter https://b.fr"
        );
        assert_eq!(letter.body.links, ["https://a.fr", "https://b.fr"]);
        let last = letter.body.spans.last().unwrap();
        assert_eq!(
            (last.text.as_str(), last.style.link),
            ("https://b.fr", Some(1))
        );
        let names: Vec<_> = letter.attachments.iter().map(|a| &a.name).collect();
        assert_eq!(names, ["IMG_1.jpg"]);
    }

    /// A company's logo inside the text is not a file to save.
    #[test]
    fn a_picture_shown_by_the_text_is_not_a_file() {
        let shop = "From: a@me.com\r\nMIME-Version: 1.0\r\n\
Content-Type: multipart/related; boundary=x\r\n\r\n--x\r\n\
Content-Type: text/html\r\n\r\n<p>Hi<img src=\"cid:logo@x\">\r\n--x\r\n\
Content-Type: image/png\r\nContent-ID: <logo@x>\r\nContent-Disposition: inline\r\n\
Content-Transfer-Encoding: base64\r\n\r\naGVsbG8=\r\n--x--\r\n";
        let letter = open(shop.as_bytes());
        assert_eq!(letter.attachments, []);
        assert_eq!(letter.body.pictures, 1);
    }

    #[test]
    fn a_row_reads_a_letter_that_is_cut_short() {
        let cut = LETTER.find(" heures").unwrap();
        let mail = row("a@b.fr", "7".into(), &LETTER.as_bytes()[..cut], 5, true);
        assert_eq!(
            (mail.from.as_str(), mail.subject.as_str()),
            ("Léa", "Dîner")
        );
        assert!(
            mail.snippet == "À huit" || mail.snippet == "plain",
            "{}",
            mail.snippet
        );
        assert_eq!(row("a", "1".into(), b"", 0, false).from, "(no sender)");
    }

    #[test]
    fn file_names_cannot_leave_the_folder_or_name_a_device() {
        assert_eq!(file_name("../../a.txt"), "a.txt");
        assert_eq!(file_name("C:\\x\\b.txt "), "b.txt");
        assert_eq!(file_name("a.txt:evil"), "a.txt_evil");
        assert_eq!(file_name("con.txt"), "_con.txt");
        assert_eq!(file_name("COM1"), "_COM1");
        assert_eq!(file_name("NUL.tar.gz"), "_NUL.tar.gz");
        assert_eq!(file_name("..."), "attachment");
        assert_eq!(file_name("gpj\u{202e}.exe"), "gpj.exe");
        assert!(file_name(&"é".repeat(900)).chars().count() <= 100);
    }

    #[test]
    fn saving_never_replaces_a_file() {
        let folder = std::env::temp_dir().join(format!("mail-save-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = |bytes: &[u8]| Attachment {
            name: "a.txt".into(),
            bytes: bytes.into(),
        };
        save(&file(b"one"), &folder).unwrap();
        let second = save(&file(b"two"), &folder).unwrap();
        assert_eq!(second.file_name().unwrap(), "a (2).txt");
        assert_eq!(std::fs::read(folder.join("a.txt")).unwrap(), b"one");
        assert_eq!(std::fs::read(second).unwrap(), b"two");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
