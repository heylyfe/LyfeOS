//! Models that are not on this computer, used only when the owner picks one:
//! a service with their own API key, or their own Claude Code, Codex or other
//! program.
//!
//! For a Claude or ChatGPT plan, Echo runs the vendor's own unchanged program,
//! which the owner signed in to themselves. Echo has no sign-in for a plan and
//! never reads, copies or stores that sign-in: Anthropic does not allow it.
//! The program gets no tools, so it can only answer; Echo's gate then checks
//! every line of the answer as it does for any other model.

use crate::engine::Engine;
use crate::planner::{
    read_sse, request_error, send, stream_request, with_words, without_screen_text, Server,
    CLOUD_PICTURES,
};
use crate::prompt::SYSTEM_PROMPT;
use crate::talk::{Said, Talk, CLOUD_LIMIT};
use crate::{PlanContext, Planner, PlannerCancellation};
use ai_cli::{find_program, program_of, words_of, Acp, Codex, Folder, Program, Unblocked};
use data_encoding::BASE64;
use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

/// A cloud model may need longer than a small local one.
const MIN_TIMEOUT: Duration = Duration::from_secs(60);
/// Thoughts count as output, so this is far more than the commands need.
const MAX_TOKENS: u64 = 4000;

/// Has no `Debug`, so that a key cannot be printed.
pub(crate) struct CloudPlanner {
    engine: Engine,
    endpoint: String,
    model: String,
    key: Option<String>,
    timeout: Duration,
    /// Off: the model gets the request and whether earlier commands worked.
    pub sees_screen: bool,
    pub words: String,
    talk: Talk,
    /// The program in the middle of a task's conversation.
    open: Option<Open>,
    /// One that is being opened for the next task.
    coming: Option<Receiver<Result<Open, String>>>,
}

/// A program of the owner that is open and holds one conversation.
enum Open {
    Claude(Program),
    Codex(Codex),
    Agent(Acp),
}

/// What it takes to open one.
#[derive(Clone)]
struct Opener {
    engine: Engine,
    endpoint: String,
    model: String,
    timeout: Duration,
}

type GoOn<'a> = &'a dyn Fn() -> Result<(), String>;

impl Opener {
    fn open(&self, go_on: GoOn) -> Result<Open, String> {
        match self.engine {
            Engine::ClaudeCode => {
                let program = find_program("claude")
                    .ok_or("Claude Code is not installed: install it, then run claude once")?;
                self.claude_code(&program).map(Open::Claude)
            }
            Engine::Codex => {
                let program = find_program("codex")
                    .ok_or("Codex is not installed: install it, then run codex login")?;
                let (model, timeout) = (&self.model, self.timeout);
                Codex::start(&program, model, SYSTEM_PROMPT, timeout, go_on).map(Open::Codex)
            }
            _ => Acp::start(&self.endpoint, &self.model, self.timeout, go_on).map(Open::Agent),
        }
    }

    /// The same program with a new, empty conversation. Claude Code holds only
    /// one, so it is another one of it.
    fn open_again(&self, old: Option<Open>, go_on: GoOn) -> Result<Open, String> {
        let again = match old {
            Some(Open::Codex(mut codex)) => codex.new_talk(go_on).map(|()| Open::Codex(codex)),
            Some(Open::Agent(mut agent)) => agent.new_talk(go_on).map(|()| Open::Agent(agent)),
            Some(Open::Claude(_)) | None => return self.open(go_on),
        };
        again.or_else(|_| self.open(go_on))
    }

    fn claude_code(&self, program: &Path) -> Result<Program, String> {
        let folder = Folder::new()?;
        let system = folder.write("instructions.txt", SYSTEM_PROMPT.as_bytes())?;
        let mut command = Command::new(program);
        command
            .args(["-p", "--input-format", "stream-json"])
            .args(["--output-format", "stream-json", "--verbose"])
            .args(["--include-partial-messages", "--no-session-persistence"])
            // No tools, connectors, hooks or project files.
            .args(["--tools", "", "--strict-mcp-config", "--setting-sources"])
            .args(["", "--disable-slash-commands", "--no-chrome"])
            .args(["--effort", "low", "--model", &self.model])
            .arg("--system-prompt-file")
            .arg(system);
        Program::start(command, folder)
    }
}

impl CloudPlanner {
    /// The address in the settings counts only for "other api". It may be left
    /// over from a local engine, and a key must not go to it.
    pub fn new(engine: Engine, url: &str, model: &str, timeout: Duration) -> Result<Self, String> {
        let model = match model.trim() {
            "" => engine.default_model().unwrap_or_default(),
            model => model,
        };
        let program = matches!(engine, Engine::ClaudeCode | Engine::Codex | Engine::Cli);
        if model.is_empty() && !program {
            return Err("planner model must not be empty".into());
        }
        if engine == Engine::Cli && program_of(url).is_none() {
            return Err(format!("the program of {url:?} is not on this PC"));
        }
        // It becomes an argument of a program, on Windows sometimes of a script.
        if program
            && engine != Engine::Cli
            && !model
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.:/@[]".contains(c))
        {
            return Err(format!("{model:?} is not a model name"));
        }
        let key = if program { None } else { engine.api_key()? };
        if key.is_none() && !program {
            return Err(format!(
                "this model needs your API key in the environment variable {}",
                engine.key_variable()
            ));
        }
        Ok(Self {
            engine,
            endpoint: match engine {
                Engine::OtherApi => https_endpoint(url)?,
                Engine::Cli => url.to_string(),
                _ => engine.default_url().unwrap_or_default().to_string(),
            },
            model: model.to_string(),
            key,
            timeout: timeout.max(MIN_TIMEOUT),
            sees_screen: false,
            words: String::new(),
            talk: Talk::new(CLOUD_LIMIT, CLOUD_PICTURES),
            open: None,
            coming: None,
        })
    }

    fn claude_api(
        &self,
        said: &[Said],
        cancel: &PlannerCancellation,
        on_chunk: &mut dyn FnMut(&str) -> Result<(), String>,
    ) -> Result<String, String> {
        let started = Instant::now();
        let mut messages: Vec<Value> = said.iter().map(claude_message).collect();
        // The next question can reuse everything up to this one.
        if let Some(content) = messages
            .last_mut()
            .and_then(|m| m["content"].as_array_mut())
        {
            if let Some(last) = content.last_mut() {
                last["cache_control"] = json!({"type": "ephemeral"});
            }
        }
        let body = json!({
            "model": self.model,
            "max_tokens": MAX_TOKENS,
            "stream": true,
            "output_config": {"effort": "low"},
            "system": [{
                "type": "text",
                "text": SYSTEM_PROMPT,
                "cache_control": {"type": "ephemeral"},
            }],
            "messages": messages,
        });
        let request = stream_request(&self.endpoint, self.timeout)
            .set("anthropic-version", "2023-06-01")
            .set("x-api-key", self.key.as_deref().unwrap_or_default());
        let response = send(request, body, self.timeout, cancel)?
            .map_err(|error| request_error(*error, "Claude"))?;
        let reader = Unblocked::new(response.into_reader());
        read_sse(reader, self.timeout, started, cancel, on_chunk)
    }

    fn opener(&self) -> Opener {
        Opener {
            engine: self.engine,
            endpoint: self.endpoint.clone(),
            model: self.model.clone(),
            timeout: self.timeout,
        }
    }

    fn is_program(&self) -> bool {
        matches!(
            self.engine,
            Engine::ClaudeCode | Engine::Codex | Engine::Cli
        )
    }
}

/// The program that was opened ahead, if it is there and works.
fn arrived(
    coming: Receiver<Result<Open, String>>,
    cancel: &PlannerCancellation,
) -> Result<Option<Open>, String> {
    loop {
        cancel.check()?;
        match coming.recv_timeout(Duration::from_millis(25)) {
            Ok(open) => return Ok(open.ok()),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(None),
        }
    }
}

/// A program that waited for a while may have ended or lost its connection. It
/// says so at once; a slow answer is no reason to ask twice.
const ENDED: Duration = Duration::from_secs(5);

/// One program holds the whole conversation, so a later question costs no new
/// start and only what is new is sent.
fn ask_program(
    opener: &Opener,
    open: &mut Option<Open>,
    coming: &mut Option<Receiver<Result<Open, String>>>,
    said: &[Said],
    cancel: &PlannerCancellation,
    on_chunk: &mut dyn FnMut(&str) -> Result<(), String>,
) -> Result<String, String> {
    if said.len() > 1 {
        let mut going_on = open.take().ok_or("the program ended")?;
        let text = going_on.ask(opener.timeout, said, cancel, on_chunk)?;
        *open = Some(going_on);
        return Ok(text);
    }
    let ready = match (coming.take(), open.take()) {
        (Some(coming), _) => arrived(coming, cancel)?,
        // The conversation got too long, in the middle of a task.
        (None, Some(old)) => Some(opener.open_again(Some(old), &|| cancel.check())?),
        (None, None) => None,
    };
    if let Some(mut waited) = ready {
        let asked = Instant::now();
        let mut heard = false;
        let result = waited.ask(opener.timeout, said, cancel, &mut |piece| {
            heard = true;
            on_chunk(piece)
        });
        match result {
            Err(_) if !heard && !cancel.is_cancelled() && asked.elapsed() < ENDED => {}
            result => {
                *open = result.is_ok().then_some(waited);
                return result;
            }
        }
    }
    let mut new = opener.open(&|| cancel.check())?;
    let text = new.ask(opener.timeout, said, cancel, on_chunk)?;
    *open = Some(new);
    Ok(text)
}

impl Open {
    fn ask(
        &mut self,
        timeout: Duration,
        said: &[Said],
        cancel: &PlannerCancellation,
        on_chunk: &mut dyn FnMut(&str) -> Result<(), String>,
    ) -> Result<String, String> {
        let question = said.last().expect("there is always a question");
        let jpeg = || question.jpeg.as_deref().map(|jpeg| BASE64.encode(jpeg));
        let go_on = || cancel.check();
        let mut text = String::new();
        let mut on_text = |piece: &str| {
            text.push_str(piece);
            on_chunk(piece)
        };
        match self {
            Self::Claude(program) => {
                let input = json!({"type": "user", "message": claude_message(question)});
                program.ask(format!("{input}\n"));
                program.answer(timeout, &go_on, &mut |event| {
                    match event["type"].as_str() {
                        Some("stream_event") => {
                            if let Some(ClaudeEvent::Text(piece)) = claude_event(&event["event"])? {
                                on_text(piece)?;
                            }
                        }
                        Some("result") if event["is_error"] == true => {
                            return Err(format!("Claude Code: {}", words_of(&event["result"])));
                        }
                        Some("result") => return Ok(true),
                        _ => {}
                    }
                    Ok(false)
                })?;
            }
            Self::Codex(codex) => codex.ask(&question.text, jpeg(), &go_on, &mut on_text)?,
            Self::Agent(agent) => {
                // It has no place for Echo's instructions, so they go in front
                // of the first question.
                let first = format!("{SYSTEM_PROMPT}\n\n{}", question.text);
                let words = if said.len() > 1 { &question.text } else { &first };
                agent.ask(words, jpeg(), &go_on, &mut on_text)?;
            }
        }
        some_text(text)
    }
}

impl Planner for CloudPlanner {
    fn plan(&mut self, task: &str) -> Result<String, String> {
        self.plan_with_context(task, &PlanContext::default())
    }

    fn plan_with_context(&mut self, task: &str, context: &PlanContext) -> Result<String, String> {
        self.plan_stream_with_context(task, context, &PlannerCancellation::new(), &mut |_| Ok(()))
    }

    fn plan_stream(
        &mut self,
        task: &str,
        cancel: &PlannerCancellation,
        on_chunk: &mut dyn FnMut(&str) -> Result<(), String>,
    ) -> Result<String, String> {
        self.plan_stream_with_context(task, &PlanContext::default(), cancel, on_chunk)
    }

    fn plan_stream_with_context(
        &mut self,
        task: &str,
        context: &PlanContext,
        cancel: &PlannerCancellation,
        on_chunk: &mut dyn FnMut(&str) -> Result<(), String>,
    ) -> Result<String, String> {
        cancel.check()?;
        let mut task = task.to_string();
        let mut context = context.clone();
        if self.sees_screen {
            if !self.words.is_empty() {
                task = with_words(&task, &self.words);
            }
        } else {
            context = without_screen_text(&context);
            context.frame_jpeg = None;
        }
        let mut talk = std::mem::replace(&mut self.talk, Talk::new(0, 0));
        let picture = self.sees_screen;
        let result = match self.engine {
            Engine::ClaudeApi => {
                talk.ask(&task, &context, picture, on_chunk, &mut |said, on_chunk| {
                    self.claude_api(said, cancel, on_chunk)
                })
            }
            engine if self.is_program() => {
                let opener = self.opener();
                let (open, coming) = (&mut self.open, &mut self.coming);
                let answer = talk.ask(&task, &context, picture, on_chunk, &mut |said, on_chunk| {
                    ask_program(&opener, open, coming, said, cancel, on_chunk)
                });
                answer.map_err(|error| match engine {
                    Engine::Cli if error != crate::CANCELLED => {
                        let name = ai_cli::command_words(&self.endpoint).swap_remove(0);
                        format!("{name}: {error}")
                    }
                    Engine::Codex if error != crate::CANCELLED && !error.starts_with("Codex") => {
                        format!("Codex: {error}")
                    }
                    _ => error,
                })
            }
            engine => {
                let server = Server {
                    endpoint: &self.endpoint,
                    model: &self.model,
                    api_key: self.key.as_deref(),
                    timeout: self.timeout,
                    extras: engine.extras(),
                    whole_reply: !engine.runs_while_writing(),
                };
                let stream = Some((cancel, on_chunk));
                server.ask(&mut talk, &task, &context, picture, stream)
            }
        };
        self.talk = talk;
        result
    }

    fn finished(&mut self) {
        self.talk.clear();
        self.get_ready();
    }

    /// Opens the program for the next task, on a thread of its own. No question
    /// is asked, so this costs nothing.
    fn get_ready(&mut self) {
        if !self.is_program() || self.coming.is_some() {
            return;
        }
        let (opener, old) = (self.opener(), self.open.take());
        let (send, coming) = channel();
        std::thread::spawn(move || {
            let _ = send.send(opener.open_again(old, &|| Ok(())));
        });
        self.coming = Some(coming);
    }

    fn rest(&mut self) {
        self.talk.clear();
        self.open = None;
        self.coming = None;
    }
}

pub(crate) enum ClaudeEvent<'a> {
    Text(&'a str),
    Done,
}

/// Reads one event of Claude's own stream format. `None` is an event without
/// text, or one in another format. Thoughts come as another kind of delta, so
/// they never count as text.
pub(crate) fn claude_event(event: &Value) -> Result<Option<ClaudeEvent<'_>>, String> {
    Ok(match event["type"].as_str() {
        Some("content_block_delta") if event["delta"]["type"] == "text_delta" => {
            event["delta"]["text"].as_str().map(ClaudeEvent::Text)
        }
        Some("message_delta") if event["delta"]["stop_reason"] == "refusal" => {
            return Err("Claude declined this request".into());
        }
        Some("error") => return Err(format!("Claude: {}", words_of(&event["error"]["message"]))),
        Some("message_stop") => Some(ClaudeEvent::Done),
        _ => None,
    })
}

fn claude_message(said: &Said) -> Value {
    let mut content = vec![json!({"type": "text", "text": said.text})];
    if let Some(jpeg) = &said.jpeg {
        content.push(json!({
            "type": "image",
            "source": {"type": "base64", "media_type": "image/jpeg", "data": BASE64.encode(jpeg)},
        }));
    }
    json!({"role": if said.by_model { "assistant" } else { "user" }, "content": content})
}

fn some_text(text: String) -> Result<String, String> {
    if text.trim().is_empty() {
        return Err("the model returned no commands".into());
    }
    Ok(text)
}

fn https_endpoint(url: &str) -> Result<String, String> {
    let url = url.trim().trim_end_matches('/');
    let rest = url
        .strip_prefix("https://")
        .ok_or("the address of another API must start with https://")?;
    let host = rest.split('/').next().unwrap_or_default();
    if host.is_empty()
        || rest
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "@?#\\".contains(c))
    {
        return Err("the address of another API is not valid".into());
    }
    Ok(if url.ends_with("/chat/completions") {
        url.to_string()
    } else if rest.contains('/') {
        format!("{url}/chat/completions")
    } else {
        format!("{url}/v1/chat/completions")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::path::PathBuf;

    fn planner(engine: Engine, endpoint: String) -> CloudPlanner {
        CloudPlanner {
            engine,
            endpoint,
            model: engine.default_model().unwrap_or("some-model").into(),
            key: Some("fake-key".into()),
            timeout: Duration::from_secs(5),
            sees_screen: false,
            words: "Tern".into(),
            talk: Talk::new(CLOUD_LIMIT, CLOUD_PICTURES),
            open: None,
            coming: None,
        }
    }

    fn screen() -> PlanContext {
        let table = json!({
            "table": "t1", "frame_seq": 1, "frame": [400, 300],
            "elements": [{"n": 1, "role": "button", "title": "Bob's invoice",
                "x": 10, "y": 10, "w": 40, "h": 20}]
        });
        PlanContext {
            frame_seq: Some(1),
            frame_width: Some(400),
            frame_height: Some(300),
            frame_jpeg: Some(b"a picture".to_vec()),
            elements: freefall_lines::elements::parse_table(table.as_object().unwrap()).ok(),
            history: vec!["c_1 failed: no Bob's invoice".into()],
            ..PlanContext::default()
        }
    }

    fn ask(planner: &mut CloudPlanner) -> Result<Vec<String>, String> {
        let mut chunks = Vec::new();
        planner.plan_stream_with_context(
            "open mail",
            &screen(),
            &PlannerCancellation::new(),
            &mut |chunk| {
                chunks.push(chunk.to_string());
                Ok(())
            },
        )?;
        Ok(chunks)
    }

    /// Answers one request and returns its head and body.
    fn service(status: &'static str, answer: String) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let served = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut head = String::new();
            while !head.ends_with("\r\n\r\n") {
                assert!(reader.read_line(&mut head).unwrap() > 0);
            }
            let length = head
                .lines()
                .find_map(|line| line.strip_prefix("Content-Length: "))
                .unwrap();
            let mut body = vec![0; length.parse().unwrap()];
            reader.read_exact(&mut body).unwrap();
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\n\r\n{answer}",
                answer.len()
            )
            .unwrap();
            head + std::str::from_utf8(&body).unwrap()
        });
        (url, served)
    }

    fn claude_stream(events: &[Value]) -> String {
        events
            .iter()
            .map(|event| {
                let kind = event["type"].as_str().unwrap();
                format!("event: {kind}\ndata: {event}\n\n")
            })
            .collect()
    }

    fn delta(kind: &str, text: &str) -> Value {
        let field = kind.trim_end_matches("_delta");
        json!({"type": "content_block_delta", "delta": {"type": kind, field: text}})
    }

    #[test]
    fn claude_gets_its_own_format_and_its_thoughts_never_run() {
        let answer = claude_stream(&[
            json!({"type": "message_start"}),
            delta("thinking_delta", "press alt+f4\n"),
            delta("text_delta", "press f5\n"),
            delta("text_delta", "done \"ok\"\n"),
            json!({"type": "message_stop"}),
        ]);
        let (url, served) = service("200 OK", answer);
        let mut planner = planner(Engine::ClaudeApi, url);
        planner.sees_screen = true;
        assert_eq!(ask(&mut planner).unwrap(), ["press f5\n", "done \"ok\"\n"]);
        let request = served.join().unwrap();
        assert!(request.contains("x-api-key: fake-key"), "{request}");
        let body: Value = serde_json::from_str(request.split("\r\n\r\n").nth(1).unwrap()).unwrap();
        assert!(body.get("temperature").is_none());
        let content = &body["messages"][0]["content"];
        assert!(content[0]["text"].as_str().unwrap().contains("Tern"));
        assert_eq!(
            content[1]["source"]["data"],
            BASE64.encode(b"a picture").as_str()
        );
    }

    #[test]
    fn no_service_sees_the_screen_unless_the_owner_allows_it() {
        let done = "data: {\"choices\":[{\"delta\":{\"content\":\"done\"}}]}\n\ndata: [DONE]\n\n";
        for engine in [
            Engine::ClaudeApi,
            Engine::OpenAiApi,
            Engine::MistralApi,
            Engine::OtherApi,
        ] {
            for sees_screen in [false, true] {
                let answer = match engine {
                    Engine::ClaudeApi => claude_stream(&[
                        delta("text_delta", "done"),
                        json!({"type": "message_stop"}),
                    ]),
                    _ => done.to_string(),
                };
                let (url, served) = service("200 OK", answer);
                let mut planner = planner(engine, url);
                planner.sees_screen = sees_screen;
                ask(&mut planner).unwrap();
                let request = served.join().unwrap();
                assert!(request.contains("open mail") && request.contains("c_1 failed"));
                let picture = BASE64.encode(b"a picture");
                for private in ["invoice", picture.as_str(), "Tern"] {
                    assert_eq!(
                        request.contains(private),
                        sees_screen,
                        "{engine:?} {private}"
                    );
                }
                if engine == Engine::OpenAiApi {
                    assert!(!request.contains("temperature"));
                    assert!(request.contains("max_completion_tokens"));
                }
            }
        }
    }

    #[test]
    fn a_refused_key_and_a_declined_request_are_said_plainly() {
        let (url, served) = service("401 Unauthorized", "{}".into());
        let error = ask(&mut planner(Engine::ClaudeApi, url)).unwrap_err();
        assert!(error.contains("key was refused"), "{error}");
        assert!(!error.contains("fake-key"));
        served.join().unwrap();

        let declined = json!({"type": "message_delta", "delta": {"stop_reason": "refusal"}});
        let (url, served) = service("200 OK", claude_stream(&[declined]));
        let error = ask(&mut planner(Engine::ClaudeApi, url)).unwrap_err();
        assert!(error.contains("declined"), "{error}");
        served.join().unwrap();
    }

    #[test]
    fn another_api_needs_https_and_a_plan_needs_a_plain_model_name() {
        for (url, endpoint) in [
            (
                "https://api.example.com",
                "https://api.example.com/v1/chat/completions",
            ),
            (
                "https://example.com/api/v1/",
                "https://example.com/api/v1/chat/completions",
            ),
            (
                "https://example.com/x/chat/completions",
                "https://example.com/x/chat/completions",
            ),
        ] {
            assert_eq!(https_endpoint(url).unwrap(), endpoint);
        }
        for url in [
            "",
            "http://example.com",
            "https://",
            "https://a@example.com",
            "https://example.com?x",
        ] {
            assert!(https_endpoint(url).is_err(), "{url}");
        }
        let new = |engine, model| {
            CloudPlanner::new(engine, "http://127.0.0.1:1", model, Duration::from_secs(1))
        };
        assert!(new(Engine::Codex, "").is_ok());
        assert!(new(Engine::ClaudeCode, "opus & calc").is_err());
    }

    #[cfg(unix)]
    mod programs {
        use super::*;
        use std::os::unix::fs::PermissionsExt;

        /// A pretend `claude` or `codex` that keeps what it got.
        fn program(folder: &Folder, script: &str) -> PathBuf {
            let path = folder
                .write("program", format!("#!/bin/sh\n{script}\n").as_bytes())
                .unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
            path
        }

        fn opener(engine: Engine) -> Opener {
            planner(engine, String::new()).opener()
        }

        fn run(script: &str, cancel: &PlannerCancellation) -> (Result<String, String>, String) {
            let folder = Folder::new().unwrap();
            let kept = folder.path().join("kept");
            // Claude Code's input stays open for the next question.
            let script = format!(
                "{{ echo \"$@\"; pwd; head -n 1; }} > '{}'\n{script}",
                kept.display()
            );
            let program = program(&folder, &script);
            let opener = opener(Engine::ClaudeCode);
            let mut open = Open::Claude(opener.claude_code(&program).unwrap());
            let said = [question("open mail")];
            let result = open.ask(opener.timeout, &said, cancel, &mut |_| Ok(()));
            drop(open);
            (result, std::fs::read_to_string(kept).unwrap_or_default())
        }

        #[test]
        fn claude_code_answers_without_tools_and_leaves_nothing_behind() {
            let event = json!({"type": "stream_event", "event": delta("text_delta", "press f5")});
            let script =
                format!("echo notice\necho '{event}'\necho '{{\"type\":\"result\"}}'\nsleep 30");
            let started = Instant::now();
            let (result, kept) = run(&script, &PlannerCancellation::new());
            assert_eq!(result.unwrap(), "press f5");
            assert!(started.elapsed() < Duration::from_secs(5), "it is ended");
            assert!(kept.contains("--tools  --strict-mcp-config"), "{kept}");
            assert!(kept.contains("open mail"));
            let folder = kept.lines().nth(1).unwrap();
            assert!(folder.contains("lyfeos-echo-") && !Path::new(folder).exists());
        }

        fn question(text: &str) -> Said {
            Said {
                by_model: false,
                text: text.into(),
                jpeg: None,
            }
        }

        #[test]
        fn one_claude_code_answers_all_questions_of_a_task() {
            let folder = Folder::new().unwrap();
            let kept = folder.path().join("kept");
            let event = json!({"type": "stream_event", "event": delta("text_delta", "press f5")});
            let program = program(
                &folder,
                &format!(
                    "echo started >> '{0}'\nwhile read -r line; do echo \"$line\" >> '{0}'\n\
                     echo '{event}'; echo '{{\"type\":\"result\"}}'; done",
                    kept.display()
                ),
            );
            let opener = opener(Engine::ClaudeCode);
            let cancel = PlannerCancellation::new();
            let ready = Open::Claude(opener.claude_code(&program).unwrap());
            let (send, coming) = channel();
            send.send(Ok(ready)).unwrap();
            let (mut open, mut coming) = (None, Some(coming));
            let mut ask = |said: &[Said]| {
                ask_program(&opener, &mut open, &mut coming, said, &cancel, &mut |_| Ok(()))
            };
            let (first, second) = (question("first"), question("second"));
            let mut talk = vec![first, question("press f5")];
            talk[1].by_model = true;
            assert_eq!(ask(&talk[..1]).unwrap(), "press f5");
            talk.push(second);
            assert_eq!(ask(&talk).unwrap(), "press f5");
            let kept = std::fs::read_to_string(kept).unwrap();
            assert_eq!(kept.matches("started").count(), 1, "{kept}");
            assert_eq!(kept.matches("first").count(), 1, "{kept}");
            assert_eq!(kept.matches("second").count(), 1, "{kept}");
        }

        #[test]
        fn a_missing_sign_in_is_said_and_a_stop_counts_at_once() {
            let script = "echo 'Error: Not logged in. Run `codex login`.' >&2; exit 1";
            let (result, _) = run(script, &PlannerCancellation::new());
            assert!(result.unwrap_err().contains("Not logged in"));

            let script = r#"echo '{"type":"result","is_error":true,"result":"Please run /login"}'"#;
            let (result, _) = run(script, &PlannerCancellation::new());
            assert!(result.unwrap_err().contains("run /login"));

            let cancel = PlannerCancellation::new();
            let stop = cancel.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(300));
                stop.cancel();
            });
            let started = Instant::now();
            let (result, _) = run("sleep 30", &cancel);
            assert!(result.unwrap_err().contains("cancelled"));
            assert!(started.elapsed() < Duration::from_secs(3));
        }
    }
}
