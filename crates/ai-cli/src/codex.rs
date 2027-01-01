//! Codex, kept open: its own "app server" answers one conversation after
//! another without a new start, and writes as it thinks of it.
//! https://developers.openai.com/codex/app-server
//!
//! It gets no shell, no connectors and a read-only folder, and is ended at the
//! first tool it tries to use. Nothing of a conversation is stored on disk.

use crate::{client, words_of, Folder, Program};
use serde_json::{json, Map, Value};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

type GoOn<'a> = &'a dyn Fn() -> Result<(), String>;

const OFF: &[&str] = &[
    "shell_tool",
    "view_image",
    "image_generation",
    "apps",
    "plugins",
    "hooks",
    "multi_agent",
    "goals",
    "memories",
];
const SETTINGS: &[&str] = &[
    "web_search=disabled",
    "agents.enabled=false",
    "notify=[]",
    "skills.bundled.enabled=false",
    "skills.include_instructions=false",
];

pub struct Codex {
    program: Program,
    /// What every conversation starts with.
    start: Value,
    talk: String,
    next_id: u64,
    timeout: Duration,
}

impl Codex {
    /// Starts the program and a first conversation. An empty `model` keeps its
    /// own. No question is sent to a model, so this costs nothing.
    pub fn start(
        program: &Path,
        model: &str,
        instructions: &str,
        timeout: Duration,
        go_on: GoOn,
    ) -> Result<Self, String> {
        let mut command = Command::new(program);
        command.arg("app-server");
        for feature in OFF {
            command.args(["--disable", feature]);
        }
        for setting in SETTINGS {
            command.args(["-c", setting]);
        }
        let mut codex = Self {
            program: Program::start(command, Folder::new()?)?,
            start: Value::Null,
            talk: String::new(),
            next_id: 0,
            timeout,
        };
        let hello = json!({"clientInfo": client()});
        codex.call("initialize", hello, go_on)?;
        let ready = json!({"method": "initialized", "params": {}});
        codex.program.ask(format!("{ready}\n"));
        let folder = json!({"cwd": codex.program.folder()});
        let own = codex.call("config/read", folder, go_on)?;
        // An empty list would keep the person's own connectors.
        let connectors: Map<String, Value> = own["config"]["mcp_servers"]
            .as_object()
            .into_iter()
            .flat_map(Map::keys)
            .map(|name| (name.clone(), json!({"enabled": false})))
            .collect();
        codex.start = json!({
            "cwd": codex.program.folder(),
            "ephemeral": true,
            "approvalPolicy": "never",
            "sandbox": "read-only",
            "baseInstructions": instructions,
            "config": {"mcp_servers": connectors},
        });
        if !model.is_empty() {
            codex.start["model"] = model.into();
        }
        codex.new_talk(go_on)?;
        Ok(codex)
    }

    /// Forgets the conversation and starts another.
    pub fn new_talk(&mut self, go_on: GoOn) -> Result<(), String> {
        let started = self.call("thread/start", self.start.clone(), go_on)?;
        self.talk = started["thread"]["id"]
            .as_str()
            .ok_or("it did not start a conversation")?
            .into();
        Ok(())
    }

    /// Asks the next question of the conversation. `jpeg` is in base64.
    pub fn ask(
        &mut self,
        text: &str,
        jpeg: Option<String>,
        go_on: GoOn,
        on_text: &mut dyn FnMut(&str) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut input = vec![json!({"type": "text", "text": text})];
        if let Some(jpeg) = jpeg {
            let url = format!("data:image/jpeg;base64,{jpeg}");
            input.insert(0, json!({"type": "image", "url": url}));
        }
        let question = json!({"threadId": self.talk, "input": input, "effort": "low"});
        let id = self.send("turn/start", question);
        let talk = self.talk.clone();
        // The pieces it wrote of the message that is under way.
        let mut pieces = 0;
        self.program.answer(self.timeout, go_on, &mut |event| {
            if event["id"] == id && event["method"].is_null() {
                return refused(event).map_or(Ok(false), Err);
            }
            let (method, about) = (event["method"].as_str(), &event["params"]);
            if !event["id"].is_null() && method.is_some() {
                return Err("it asked for something Echo does not give".into());
            }
            if about["threadId"] != talk.as_str() {
                return Ok(false);
            }
            match method {
                Some("item/agentMessage/delta") => {
                    let piece = about["delta"].as_str().unwrap_or_default();
                    pieces += piece.len();
                    on_text(piece)?;
                }
                Some("item/started" | "item/completed") => match about["item"]["type"].as_str() {
                    Some("agentMessage") if method == Some("item/completed") => {
                        // One that did not come in pieces.
                        if std::mem::take(&mut pieces) == 0 {
                            on_text(about["item"]["text"].as_str().unwrap_or_default())?;
                        }
                    }
                    Some("agentMessage" | "userMessage" | "reasoning") | None => {}
                    Some(_) => {
                        return Err("it tried to use its own tools, so Echo stopped it".into())
                    }
                },
                Some("turn/completed") => {
                    let turn = &about["turn"];
                    return match turn["status"].as_str() {
                        Some("failed") => Err(words_of(&turn["error"]["message"])),
                        Some("interrupted") => Err("it stopped early".into()),
                        _ => Ok(true),
                    };
                }
                _ => {}
            }
            Ok(false)
        })
    }

    fn send(&mut self, method: &str, params: Value) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let question = json!({"method": method, "id": id, "params": params});
        self.program.ask(format!("{question}\n"));
        id
    }

    fn call(&mut self, method: &str, params: Value, go_on: GoOn) -> Result<Value, String> {
        let id = self.send(method, params);
        let mut result = Value::Null;
        self.program.answer(self.timeout, go_on, &mut |event| {
            if event["id"] != id || !event["method"].is_null() {
                return Ok(false);
            }
            if let Some(error) = refused(event) {
                return Err(error);
            }
            result = event["result"].clone();
            Ok(true)
        })?;
        Ok(result)
    }
}

fn refused(event: &Value) -> Option<String> {
    let error = &event["error"];
    (!error.is_null()).then(|| words_of(&error["message"]))
}
