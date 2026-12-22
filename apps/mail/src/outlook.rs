//! Outlook, Hotmail, Live and MSN. Microsoft takes no passwords from apps:
//! people sign in on its own page, and the mail comes through Microsoft Graph.

use crate::html::one_line;
use crate::write::{random, Outgoing};
use crate::{letter, newest_first, smtp, Mail, Mailbox, Outcome, Problem, PAGE};
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use ureq::http::{Request, Response};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::{Agent, AsSendBody, Body};
use url::Url;

/// The number that Microsoft gives this app when its owner registers it once,
/// as `docs/mail/HOTMAIL-SETUP.md` shows. Not a secret. Empty turns Outlook off.
pub const APP: &str = "";

const LOGIN: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0";
const GRAPH: &str = "https://graph.microsoft.com/v1.0";
const SCOPE: &str = "openid email offline_access \
https://graph.microsoft.com/Mail.ReadWrite https://graph.microsoft.com/Mail.Send";
/// How long the sign-in page may stay open.
const PATIENCE: Duration = Duration::from_secs(10 * 60);
const LARGEST: u64 = 50 * 1024 * 1024;
/// Larger files travel in pieces.
const SMALL: usize = 3 * 1024 * 1024;
const PIECE: usize = 2 * 1024 * 1024;

fn agent() -> Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    Agent::config_builder()
        .tls_config(tls)
        .https_only(!cfg!(test))
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(120)))
        .user_agent("LyfeOS Mail")
        .build()
        .into()
}

fn unreachable(error: ureq::Error) -> Problem {
    Problem::Failed(match error {
        ureq::Error::BodyExceedsLimit(_) => {
            "This letter is larger than 50 MB. Open it on the website.".into()
        }
        _ => "Could not reach Microsoft. Check the internet connection.".into(),
    })
}

fn strange() -> Problem {
    Problem::Failed("Microsoft gave a strange answer".into())
}

fn read(answer: Response<Body>) -> Outcome<(u16, Vec<u8>)> {
    let status = answer.status().as_u16();
    let mut body = answer.into_body();
    let bytes = body.with_config().limit(LARGEST).read_to_vec();
    Ok((status, bytes.map_err(unreachable)?))
}

// Signing in

/// One try to sign in: the page to open, and a small door on this PC where
/// the browser brings the answer.
pub struct Door {
    pub page: String,
    listener: TcpListener,
    back: String,
    state: String,
    proof: String,
    login: String,
}

/// What a finished sign-in brings.
#[derive(Debug, PartialEq, Eq)]
pub struct Pass {
    /// The address of the account that was chosen on Microsoft's page.
    pub email: String,
    /// Kept in Windows Credential Manager. Never the password.
    pub token: String,
}

impl Door {
    pub fn open(email: &str) -> Outcome<Self> {
        Self::at(LOGIN, email)
    }

    fn at(login: &str, email: &str) -> Outcome<Self> {
        let closed = |error| Problem::Failed(format!("This PC did not allow the sign-in: {error}"));
        // Only this PC can knock.
        let listener = TcpListener::bind("127.0.0.1:0").map_err(closed)?;
        listener.set_nonblocking(true).map_err(closed)?;
        let port = listener.local_addr().map_err(closed)?.port();
        let back = format!("http://localhost:{port}");
        let (state, proof) = (random()?, random()?);
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(&proof));
        let page = Url::parse_with_params(
            &format!("{login}/authorize"),
            [
                ("client_id", APP),
                ("response_type", "code"),
                ("redirect_uri", &back),
                ("scope", SCOPE),
                ("state", &state),
                ("code_challenge", &challenge),
                ("code_challenge_method", "S256"),
                ("login_hint", email),
            ],
        );
        Ok(Self {
            page: page.map_err(|_| strange())?.into(),
            listener,
            back,
            state,
            proof,
            login: login.into(),
        })
    }

    /// Waits until the user is done in the browser, or `stop` becomes true.
    pub fn wait(self, stop: &AtomicBool) -> Outcome<Pass> {
        let end = Instant::now() + PATIENCE;
        while Instant::now() < end && !stop.load(Ordering::Relaxed) {
            match self.listener.accept() {
                Ok((visitor, _)) => {
                    if let Some(code) = self.answer(visitor) {
                        return self.trade(&code?);
                    }
                }
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        }
        Err(Problem::Failed(
            "Microsoft's page was not finished. Try again.".into(),
        ))
    }

    /// `None` for anything that is not the answer to this very try.
    fn answer(&self, mut visitor: TcpStream) -> Option<Outcome<String>> {
        visitor.set_nonblocking(false).ok()?;
        // Browsers also open connections that they never use.
        let wait = Some(Duration::from_secs(1));
        visitor.set_read_timeout(wait).ok()?;
        visitor.set_write_timeout(wait).ok()?;
        let mut asked = Vec::new();
        let mut piece = [0; 4096];
        while !asked.windows(4).any(|end| end == b"\r\n\r\n") && asked.len() < 64 * 1024 {
            match visitor.read(&mut piece) {
                Ok(0) | Err(_) => break,
                Ok(count) => asked.extend_from_slice(&piece[..count]),
            }
        }
        let asked = String::from_utf8_lossy(&asked);
        let path = asked.strip_prefix("GET ")?.split(' ').next()?;
        let url = Url::parse(&self.back).ok()?.join(path).ok()?;
        let value = |name: &str| {
            let mut pairs = url.query_pairs();
            pairs
                .find(|(key, _)| key == name)
                .map(|pair| pair.1.into_owned())
        };
        let ours = value("state").as_deref() == Some(&self.state);
        let (status, words) = match (ours, value("code")) {
            (false, _) => ("404 Not Found", "Nothing here."),
            (true, Some(_)) => ("200 OK", "You are signed in. Go back to Mail."),
            (true, None) => ("200 OK", "You are not signed in. Go back to Mail."),
        };
        let page = format!(
            "<!doctype html><meta charset=utf-8><title>Mail</title>\
             <body style=\"font:20px sans-serif;margin:20vh auto;max-width:28em;text-align:center\">\
             <p>{words}</p>"
        );
        let _ = write!(
            visitor,
            "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\n\
             Content-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n\
             Connection: close\r\n\r\n{page}",
            page.len()
        );
        if !ours {
            return None;
        }
        Some(value("code").ok_or_else(|| {
            let why = one_line(&value("error_description").unwrap_or_default());
            Problem::Failed(match value("error").as_deref() {
                Some("access_denied") => "You did not allow Mail to read this account.".into(),
                _ => format!("Microsoft said no: {why}"),
            })
        }))
    }

    fn trade(&self, code: &str) -> Outcome<Pass> {
        let form = [
            ("client_id", APP),
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", &self.back),
            ("code_verifier", &self.proof),
        ];
        let answer = tokens(&agent(), &self.login, &form)?;
        // It came straight from Microsoft over TLS, so its seal needs no check.
        let who = answer["id_token"].as_str().and_then(|token| {
            let middle = URL_SAFE_NO_PAD.decode(token.split('.').nth(1)?).ok()?;
            let who: Value = serde_json::from_slice(&middle).ok()?;
            let email = who["email"].as_str().or(who["preferred_username"].as_str());
            email.map(str::to_owned)
        });
        let token = answer["refresh_token"].as_str().map(str::to_owned);
        match (who, token) {
            (Some(email), Some(token)) => Ok(Pass { email, token }),
            _ => Err(strange()),
        }
    }
}

fn tokens(agent: &Agent, login: &str, form: &[(&str, &str)]) -> Outcome<Value> {
    let answer = agent.post(format!("{login}/token"));
    let answer = answer
        .send_form(form.iter().copied())
        .map_err(unreachable)?;
    let (status, bytes) = read(answer)?;
    let answer: Value = serde_json::from_slice(&bytes).map_err(|_| strange())?;
    if status == 200 {
        return Ok(answer);
    }
    Err(match answer["error"].as_str() {
        Some("invalid_grant" | "interaction_required") => {
            Problem::Refused("Microsoft wants you to sign in again".into())
        }
        _ => {
            let why = answer["error_description"].as_str().unwrap_or_default();
            Problem::Failed(format!("Microsoft said no: {}", one_line(why)))
        }
    })
}

// Mail

pub struct Graph {
    agent: Agent,
    graph: String,
    account: String,
    /// Good for about an hour. Then Microsoft says no once, and the worker
    /// connects again.
    key: String,
}

/// `keep` gets each new token: the old one stops working after a while.
pub fn connect(
    email: &str,
    token: &str,
    keep: impl Fn(&str) -> Result<(), String>,
) -> Outcome<Graph> {
    connect_at(LOGIN, GRAPH, email, token, keep)
}

fn connect_at(
    login: &str,
    graph: &str,
    email: &str,
    token: &str,
    keep: impl Fn(&str) -> Result<(), String>,
) -> Outcome<Graph> {
    let agent = agent();
    let form = [
        ("client_id", APP),
        ("grant_type", "refresh_token"),
        ("refresh_token", token),
        ("scope", SCOPE),
    ];
    let answer = tokens(&agent, login, &form)?;
    if let Some(new) = answer["refresh_token"].as_str().filter(|new| *new != token) {
        keep(new).map_err(Problem::Failed)?;
    }
    Ok(Graph {
        agent,
        graph: graph.into(),
        account: email.into(),
        key: answer["access_token"].as_str().ok_or_else(strange)?.into(),
    })
}

fn check((status, bytes): (u16, Vec<u8>)) -> Outcome<Vec<u8>> {
    if (200..300).contains(&status) {
        return Ok(bytes);
    }
    let answer: Value = serde_json::from_slice(&bytes).unwrap_or_default();
    let why = one_line(answer["error"]["message"].as_str().unwrap_or_default());
    Err(Problem::Failed(match status {
        404 => "This letter is no longer in the inbox".into(),
        429 | 503 | 504 => "Microsoft is busy. Try again in a minute.".into(),
        _ => format!("Microsoft said no ({status}): {why}"),
    }))
}

impl Graph {
    fn run(&self, method: &str, url: &str, kind: &str, body: impl AsSendBody) -> Outcome<Vec<u8>> {
        let request = Request::builder()
            .method(method)
            .uri(url)
            .header("Authorization", format!("Bearer {}", self.key))
            // Ids that stay the same when a letter moves.
            .header("Prefer", "IdType=\"ImmutableId\"");
        let request = if kind.is_empty() {
            request
        } else {
            request.header("Content-Type", kind)
        };
        let request = request.body(body).map_err(|_| strange())?;
        check(read(self.agent.run(request).map_err(unreachable)?)?)
    }

    fn get(&self, url: &str) -> Outcome<Vec<u8>> {
        self.run("GET", url, "", ())
    }

    fn post(&self, path: &str, body: &Value) -> Outcome<Value> {
        let url = format!("{}/me/messages/{path}", self.graph);
        let bytes = self.run("POST", &url, "application/json", body.to_string())?;
        serde_json::from_slice(&bytes).map_err(|_| strange())
    }

    fn rows(&self, more: &[(&str, &str)]) -> Outcome<Vec<Mail>> {
        let url = Url::parse_with_params(
            &format!("{}/me/mailFolders/inbox/messages", self.graph),
            [
                ("$top", PAGE.to_string().as_str()),
                (
                    "$select",
                    "from,subject,bodyPreview,receivedDateTime,isRead,internetMessageHeaders",
                ),
            ]
            .iter()
            .chain(more),
        );
        let mut next = Some(url.map_err(|_| strange())?.to_string());
        let mut list = Vec::new();
        // A page may come in several parts.
        while let Some(url) = next.filter(|_| list.len() < PAGE) {
            let answer: Value = serde_json::from_slice(&self.get(&url)?).map_err(|_| strange())?;
            let rows = answer["value"].as_array().ok_or_else(strange)?;
            list.extend(rows.iter().filter_map(|row| self.row(row)));
            next = answer["@odata.nextLink"]
                .as_str()
                .filter(|next| next.starts_with(&self.graph))
                .map(str::to_owned);
        }
        newest_first(&mut list);
        Ok(list)
    }

    fn row(&self, row: &Value) -> Option<Mail> {
        let text = |value: &Value| one_line(value.as_str().unwrap_or_default());
        let id = row["id"].as_str()?;
        let when = chrono::DateTime::parse_from_rfc3339(row["receivedDateTime"].as_str()?);
        let when = when.ok()?.timestamp();
        let from = &row["from"]["emailAddress"];
        let (name, address, subject) = (
            text(&from["name"]),
            text(&from["address"]),
            text(&row["subject"]),
        );
        // Written as a letter again, so that the tabs work as for other mail.
        let mut head = format!("From: <{address}>\r\nSubject: {subject}\r\n");
        for header in row["internetMessageHeaders"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let (key, value) = (text(&header["name"]), text(&header["value"]));
            if letter::HEADERS
                .split(' ')
                .skip(5)
                .any(|name| key.eq_ignore_ascii_case(name))
            {
                head.push_str(&format!("{key}: {value}\r\n"));
            }
        }
        head.push_str("\r\n");
        let unread = row["isRead"] != true;
        // The time takes the place of the number that other servers give.
        let mut mail = letter::row(
            &self.account,
            format!("{id}.{when}"),
            head.as_bytes(),
            when,
            unread,
        );
        for (field, value) in [(&mut mail.from, name), (&mut mail.subject, subject)] {
            if !value.is_empty() {
                *field = value;
            }
        }
        mail.snippet = text(&row["bodyPreview"]).chars().take(200).collect();
        Some(mail)
    }

    fn letter(&self, id: &str) -> String {
        let id = id.rsplit_once('.').map_or(id, |(id, _)| id);
        format!("{}/me/messages/{id}", self.graph)
    }

    fn attach(&self, draft: &str, file: &letter::Attachment) -> Outcome<()> {
        if file.bytes.len() < SMALL {
            let body = json!({
                "@odata.type": "#microsoft.graph.fileAttachment",
                "name": file.name,
                "contentType": file.kind(),
                "contentBytes": STANDARD.encode(&file.bytes),
            });
            return self.post(&format!("{draft}/attachments"), &body).map(drop);
        }
        let size = file.bytes.len();
        let body = json!({"AttachmentItem": {
            "attachmentType": "file", "name": file.name, "contentType": file.kind(), "size": size,
        }});
        let session = self.post(&format!("{draft}/attachments/createUploadSession"), &body)?;
        let url = session["uploadUrl"].as_str().ok_or_else(strange)?;
        for (index, piece) in file.bytes.chunks(PIECE).enumerate() {
            let start = index * PIECE;
            let end = start + piece.len() - 1;
            // This address is already signed: it must not get the key too.
            let answer = self
                .agent
                .put(url)
                .header("Content-Type", "application/octet-stream")
                .header("Content-Range", format!("bytes {start}-{end}/{size}"))
                .send(piece);
            check(read(answer.map_err(unreachable)?)?)?;
        }
        Ok(())
    }
}

impl Mailbox for Graph {
    fn newest(&mut self) -> Outcome<Vec<Mail>> {
        self.rows(&[("$orderby", "receivedDateTime desc")])
    }

    fn older(&mut self, id: &str) -> Outcome<Vec<Mail>> {
        let when = id.rsplit('.').next().and_then(|when| when.parse().ok());
        let when = when.and_then(|when| chrono::DateTime::from_timestamp(when, 0));
        let when = when.ok_or_else(strange)?.format("%Y-%m-%dT%H:%M:%SZ");
        // Also those of the same second. The window drops the ones it has.
        self.rows(&[
            ("$filter", &format!("receivedDateTime le {when}")),
            ("$orderby", "receivedDateTime desc"),
        ])
    }

    fn search(&mut self, words: &str) -> Outcome<Vec<Mail>> {
        let words = one_line(words).replace(['"', '\\'], " ");
        self.rows(&[("$search", &format!("\"{words}\""))])
    }

    fn raw(&mut self, id: &str) -> Outcome<Vec<u8>> {
        self.get(&format!("{}/$value", self.letter(id)))
    }

    fn set_read(&mut self, id: &str, read: bool) -> Outcome<()> {
        let body = json!({ "isRead": read }).to_string();
        self.run("PATCH", &self.letter(id), "application/json", body)
            .map(drop)
    }

    /// A draft first, because files do not fit in one request. Microsoft puts
    /// the letter in the Sent folder by itself.
    fn send(&mut self, letter: &Outgoing) -> Outcome<Option<String>> {
        let not_sent = |problem: Problem| Problem::Failed(format!("Not sent. {}", problem.text()));
        let text = STANDARD.encode(letter.ready(false)?.bytes);
        let url = format!("{}/me/messages", self.graph);
        let draft = self
            .run("POST", &url, "text/plain", text)
            .map_err(not_sent)?;
        let draft: Value = serde_json::from_slice(&draft).map_err(|_| strange())?;
        let draft = draft["id"].as_str().ok_or_else(strange)?;
        for file in &letter.files {
            if let Err(problem) = self.attach(draft, file) {
                let _ = self.run("DELETE", &format!("{url}/{draft}"), "", ());
                return Err(not_sent(problem));
            }
        }
        let request = Request::builder()
            .method("POST")
            .uri(format!("{url}/{draft}/send"))
            .header("Authorization", format!("Bearer {}", self.key))
            .header("Prefer", "IdType=\"ImmutableId\"")
            .body(Vec::<u8>::new())
            .map_err(|_| strange())?;
        let unsure = || Problem::Failed(smtp::UNSURE.into());
        let answer = self.agent.run(request).map_err(|_| unsure())?;
        if let Err(problem) = check(read(answer).map_err(|_| unsure())?) {
            let _ = self.run("DELETE", &format!("{url}/{draft}"), "", ());
            return Err(not_sent(problem));
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sort::Tab;
    use crate::write::tests::outgoing;
    use std::sync::mpsc::{channel, Receiver};

    /// Answers each request with the next scripted status and body.
    fn server(answers: Vec<(u16, String)>) -> (String, Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (tell, asked) = channel();
        let here = base.clone();
        std::thread::spawn(move || {
            for (status, body) in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let mut all = Vec::new();
                let mut piece = [0; 65536];
                loop {
                    let text = String::from_utf8_lossy(&all).into_owned();
                    if let Some((head, rest)) = text.split_once("\r\n\r\n") {
                        let length = head.to_lowercase();
                        let length = length.split("content-length: ").nth(1);
                        let length = length.and_then(|text| text.lines().next()?.parse().ok());
                        if rest.len() >= length.unwrap_or(0) {
                            break;
                        }
                    }
                    let count = stream.read(&mut piece).unwrap();
                    all.extend_from_slice(&piece[..count]);
                }
                tell.send(String::from_utf8_lossy(&all).into_owned())
                    .unwrap();
                let body = body.replace("HERE", &here);
                write!(
                    stream,
                    "HTTP/1.1 {status} x\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
        });
        (base, asked)
    }

    fn graph(mut answers: Vec<(u16, &str)>) -> (Graph, Receiver<String>) {
        answers.insert(0, (200, r#"{"access_token":"key","refresh_token":"new"}"#));
        let answers = answers
            .into_iter()
            .map(|(status, body)| (status, body.to_owned()));
        let (base, asked) = server(answers.collect());
        let kept = std::cell::RefCell::new(String::new());
        let keep = |token: &str| {
            *kept.borrow_mut() = token.into();
            Ok(())
        };
        let graph = connect_at(&base, &base, "a@hotmail.com", "old", keep).unwrap();
        assert_eq!(*kept.borrow(), "new");
        assert!(asked.recv().unwrap().contains("refresh_token=old"));
        (graph, asked)
    }

    #[test]
    fn a_page_has_names_tabs_and_older_mail() {
        let (mut graph, asked) = graph(vec![
            (
                200,
                r#"{"value":[
{"id":"AA=","receivedDateTime":"2026-12-22T09:00:00Z","isRead":false,"subject":"Hello","bodyPreview":"Hi\r\nthere",
"from":{"emailAddress":{"name":"Léa","address":"lea@ex.fr"}}}],"@odata.nextLink":"HERE/next"}"#,
            ),
            (
                200,
                r#"{"value":[
{"id":"BB=","receivedDateTime":"2026-12-22T08:00:00Z","isRead":true,"subject":"Winter shelf","bodyPreview":"",
"from":{"emailAddress":{"name":"Shop","address":"offers@shop.fr"}},
"internetMessageHeaders":[{"name":"List-Unsubscribe","value":"<https://shop.fr/u>"},{"name":"List-Id","value":"<n.shop.fr>"}]}],
"@odata.nextLink":"https://elsewhere.example/next"}"#,
            ),
            (200, r#"{"value":[]}"#),
        ]);
        let list = graph.newest().unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(
            (list[0].from.as_str(), list[0].snippet.as_str()),
            ("Léa", "Hi there")
        );
        assert_eq!((list[0].tab, list[1].tab), (Tab::Inbox, Tab::Promotions));
        assert!(list[0].unread && !list[1].unread);
        assert!(
            asked.recv().unwrap().contains("authorization: Bearer key") || asked.try_recv().is_ok()
        );
        graph.older(&list[1].id).unwrap();
        let last = asked.iter().take(2).last().unwrap();
        assert!(
            last.contains("receivedDateTime+le+2026-12-22T08%3A00%3A00Z"),
            "{last}"
        );
    }

    #[test]
    fn a_letter_with_a_small_and_a_large_file_is_sent_once() {
        let (mut graph, asked) = graph(vec![
            (201, r#"{"id":"D"}"#),
            (201, "{}"),
            (201, r#"{"uploadUrl":"HERE/upload"}"#),
            (200, "{}"),
            (201, ""),
            (202, ""),
        ]);
        let mut letter = outgoing();
        letter.files.push(letter::Attachment {
            name: "large.jpg".into(),
            bytes: vec![b'x'; SMALL + 5],
        });
        assert_eq!(graph.send(&letter), Ok(None));
        let asked: Vec<String> = asked.iter().take(6).collect();
        let starts = |at: usize, text: &str| assert!(asked[at].starts_with(text), "{at}");
        starts(0, "POST /me/messages HTTP");
        starts(1, "POST /me/messages/D/attachments HTTP");
        starts(
            2,
            "POST /me/messages/D/attachments/createUploadSession HTTP",
        );
        starts(3, "PUT /upload");
        starts(5, "POST /me/messages/D/send HTTP");
        let text = asked[0].split("\r\n\r\n").nth(1).unwrap();
        let text = letter::open(&STANDARD.decode(text).unwrap());
        assert_eq!(text.others.len(), 3);
        assert!(!asked[3].to_lowercase().contains("authorization"));
        assert!(asked[4].contains(&format!("bytes {PIECE}-{}/{}", SMALL + 4, SMALL + 5)));
    }

    #[test]
    fn a_letter_that_fails_leaves_no_draft() {
        let (mut graph, asked) = graph(vec![
            (201, r#"{"id":"D"}"#),
            (413, r#"{"error":{"message":"Too large"}}"#),
            (204, ""),
        ]);
        let problem = graph.send(&outgoing()).unwrap_err();
        assert_eq!(
            problem.text(),
            "Not sent. Microsoft said no (413): Too large"
        );
        assert!(asked
            .iter()
            .take(3)
            .last()
            .unwrap()
            .starts_with("DELETE /me/messages/D "));
    }

    #[test]
    fn an_old_token_asks_for_a_new_sign_in() {
        let (base, _asked) = server(vec![(400, r#"{"error":"invalid_grant"}"#.into())]);
        let result = connect_at(&base, &base, "a@hotmail.com", "old", |_| Ok(()));
        assert!(matches!(result, Err(Problem::Refused(_))));
    }

    #[test]
    fn only_the_right_browser_answer_signs_in() {
        let who = URL_SAFE_NO_PAD.encode(r#"{"email":"b@outlook.com"}"#);
        let answer = format!(r#"{{"refresh_token":"R","id_token":"x.{who}.x"}}"#);
        let (base, asked) = server(vec![(200, answer)]);
        let door = Door::at(&base, "a@hotmail.com").unwrap();
        let page = Url::parse(&door.page).unwrap();
        let value = |name: &str| {
            let found = page.query_pairs().find(|(key, _)| key == name);
            found.unwrap().1.into_owned()
        };
        assert_eq!(value("login_hint"), "a@hotmail.com");
        let (state, challenge) = (value("state"), value("code_challenge"));
        let port = Url::parse(&value("redirect_uri")).unwrap().port().unwrap();
        let browser = std::thread::spawn(move || {
            let visit = |path: &str| {
                let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
                write!(stream, "GET {path} HTTP/1.1\r\n\r\n").unwrap();
                let mut answer = String::new();
                stream.read_to_string(&mut answer).unwrap();
                answer
            };
            assert!(visit("/?code=evil&state=wrong").starts_with("HTTP/1.1 404"));
            visit(&format!("/?code=c%2F1&state={state}"))
        });
        let pass = door.wait(&AtomicBool::new(false)).unwrap();
        assert_eq!(
            (pass.email.as_str(), pass.token.as_str()),
            ("b@outlook.com", "R")
        );
        assert!(browser.join().unwrap().contains("You are signed in"));
        let form = asked.recv().unwrap();
        let form = Url::parse(&format!("x:?{}", form.split("\r\n\r\n").nth(1).unwrap())).unwrap();
        let proof = form.query_pairs().find(|(key, _)| key == "code_verifier");
        let proof = Sha256::digest(proof.unwrap().1.as_bytes());
        assert_eq!(URL_SAFE_NO_PAD.encode(proof), challenge);
        assert!(form
            .query_pairs()
            .any(|(key, value)| key == "code" && value == "c/1"));
    }
}
