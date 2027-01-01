//! A pretend `codex app-server`, as a shell script.
#![cfg(unix)]

use ai_cli::{Codex, Folder};
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

const START: &str = r#"#!/bin/sh
echo "$@" >> "$0.kept"
say() { printf '%s\n' "$1"; }
get() { read -r line; printf '%s\n' "$line" >> "$0.kept"; }
get; say '{"id":0,"result":{}}'
get
get; say '{"id":1,"result":{"config":{"mcp_servers":{"mine":{"command":"x"}}}}}'
get; say '{"id":2,"result":{"thread":{"id":"t1"}}}'
"#;

/// Starts it, lets `ask` talk to it and returns what it got.
fn with(then: &str, ask: impl FnOnce(&mut Codex)) -> String {
    let folder = Folder::new().unwrap();
    let script = folder.write("codex", format!("{START}{then}").as_bytes());
    let script = script.unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    let limit = Duration::from_secs(5);
    let mut codex = Codex::start(&script, "", "only commands", limit, &|| Ok(())).unwrap();
    ask(&mut codex);
    drop(codex);
    std::fs::read_to_string(folder.path().join("codex.kept")).unwrap()
}

fn question(codex: &mut Codex, text: &str) -> (Result<(), String>, Vec<String>) {
    let mut pieces = Vec::new();
    let answer = codex.ask(text, Some("cGlj".into()), &|| Ok(()), &mut |piece| {
        pieces.push(piece.to_string());
        Ok(())
    });
    (answer, pieces)
}

#[test]
fn one_codex_answers_task_after_task_while_it_writes() {
    let turn = |id: u8, talk: &str, words: &str| {
        format!(
            r#"get; say '{{"id":{id},"result":{{}}}}'
say '{{"method":"item/started","params":{{"threadId":"{talk}","item":{{"type":"reasoning"}}}}}}'
say '{{"method":"item/agentMessage/delta","params":{{"threadId":"old","delta":"press alt+f4"}}}}'
{words}
say '{{"method":"turn/completed","params":{{"threadId":"{talk}","turn":{{"status":"completed"}}}}}}'
"#
        )
    };
    let pieces = r#"say '{"method":"item/agentMessage/delta","params":{"threadId":"t1","delta":"press "}}'
say '{"method":"item/agentMessage/delta","params":{"threadId":"t1","delta":"f5"}}'
say '{"method":"item/completed","params":{"threadId":"t1","item":{"type":"agentMessage","text":"press f5"}}}'"#;
    let whole = r#"say '{"method":"item/completed","params":{"threadId":"t2","item":{"type":"agentMessage","text":"press f6"}}}'"#;
    let script = turn(3, "t1", pieces)
        + "get; say '{\"id\":4,\"result\":{\"thread\":{\"id\":\"t2\"}}}'\n"
        + &turn(5, "t2", whole);
    let kept = with(&script, |codex| {
        let (answer, pieces) = question(codex, "first");
        assert_eq!((answer, pieces), (Ok(()), vec!["press ".into(), "f5".into()]));
        codex.new_talk(&|| Ok(())).unwrap();
        let (answer, pieces) = question(codex, "second");
        assert_eq!((answer, pieces), (Ok(()), vec!["press f6".into()]));
    });
    assert_eq!(kept.matches("app-server").count(), 1, "{kept}");
    assert!(kept.contains("--disable shell_tool"), "{kept}");
    for part in [
        r#""ephemeral":true"#,
        r#""sandbox":"read-only""#,
        r#""mine":{"enabled":false}"#,
        r#""baseInstructions":"only commands""#,
        "data:image/jpeg;base64,cGlj",
        r#""threadId":"t2""#,
    ] {
        assert!(kept.contains(part), "{part} in {kept}");
    }
}

#[test]
fn a_codex_that_uses_a_tool_or_fails_is_stopped() {
    let item = r#"{"method":"item/started","params":{"threadId":"t1","item":{"type":"commandExecution"}}}"#;
    let wants = r#"{"id":9,"method":"item/commandExecution/requestApproval","params":{}}"#;
    let failed = r#"{"method":"turn/completed","params":{"threadId":"t1","turn":{"status":"failed","error":{"message":"Not logged in"}}}}"#;
    let refused = r#"{"id":3,"error":{"message":"no such model"}}"#;
    for (line, says) in [
        (item, "its own tools"),
        (wants, "does not give"),
        (failed, "Not logged in"),
        (refused, "no such model"),
    ] {
        with(&format!("get; say '{line}'; sleep 5"), |codex| {
            let (answer, pieces) = question(codex, "hi");
            assert!(answer.unwrap_err().contains(says), "{line}");
            assert!(pieces.is_empty());
        });
    }
}
