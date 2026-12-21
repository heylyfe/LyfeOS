use notepad::fake::FakeFs;
use notepad::fs::FsBackend;
use notepad::vault::Vault;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use vault_mcp::{Policy, Server};

fn server_with(files: &[(&str, &str)], policy: Policy) -> (Arc<FakeFs>, Server) {
    let fs = Arc::new(FakeFs::new());
    for (rel, text) in files {
        fs.put_file_direct(&Path::new("/vault").join(rel), text.as_bytes());
    }
    let mut vault = Vault::open(fs.clone(), Path::new("/vault"), Path::new("/cache")).unwrap();
    vault.set_clock(Some(1_766_334_600_000)); // 2025-12-21T16:30:00Z
    (fs.clone(), Server::new(vault, fs, policy))
}

fn sample() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            "Projects/LyfeOS.md",
            "# LyfeOS\n\nWindows apps in Rust. See [[Roadmap]] and [[Secret plans]].\n",
        ),
        (
            "Roadmap.md",
            "# Roadmap\n\nPhase one: Explorer. Back to [[LyfeOS]].\n",
        ),
        ("Private/Diary.md", "# Diary\n\nLyfeOS thoughts.\n"),
        ("Secret plans.md", "# Secret\n\nLyfeOS launch.\n"),
        (
            "Keys.md",
            "# Keys\n\nLyfeOS deploy token: ghp_abcdefghijklmnopqrstuvwxyz0123456789\n",
        ),
        ("Health/Notes.md", "# Health\n\nLyfeOS reminder.\n"),
        ("Opted out.md", "---\nai: false\n---\n# Opted\n\nLyfeOS.\n"),
        ("Inbox/Existing.md", "# Existing\n\nfirst line\n"),
    ]
}

fn call(server: &mut Server, id: i64, method: &str, params: Value) -> Value {
    let line =
        json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string();
    serde_json::from_str(&server.handle_line(&line).expect("reply")).unwrap()
}

fn tool(server: &mut Server, name: &str, args: Value) -> (bool, Value) {
    let reply = call(
        server,
        9,
        "tools/call",
        json!({ "name": name, "arguments": args }),
    );
    let result = &reply["result"];
    let is_error = result["isError"].as_bool().unwrap();
    let data = if is_error {
        Value::String(result["content"][0]["text"].as_str().unwrap().to_string())
    } else {
        result["structuredContent"].clone()
    };
    (is_error, data)
}

fn paths(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|v| v["path"].as_str().unwrap_or("null").to_string())
        .collect()
}

fn read_only() -> Policy {
    Policy::new(false, &["Health/".to_string()])
}

#[test]
fn initialize_negotiates_version_and_names_server() {
    let (_, mut s) = server_with(&[], read_only());
    let r = call(
        &mut s,
        1,
        "initialize",
        json!({ "protocolVersion": "2025-06-18", "clientInfo": { "name": "claude-ai" } }),
    );
    assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(r["result"]["serverInfo"]["name"], "lyfeos-vault");
    let r = call(
        &mut s,
        2,
        "initialize",
        json!({ "protocolVersion": "1999-01-01" }),
    );
    assert_eq!(r["result"]["protocolVersion"], "2025-11-25");
    // Notifications get no reply.
    assert!(s
        .handle_line(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)
        .is_none());
}

#[test]
fn stateless_2026_clients_work_without_initialize() {
    let (_, mut s) = server_with(&sample(), read_only());
    let r = call(&mut s, 1, "server/discover", json!({}));
    assert!(r["result"]["supportedVersions"]
        .as_array()
        .unwrap()
        .contains(&json!("2026-07-28")));
    assert_eq!(r["result"]["resultType"], "complete");
    let meta = json!({ "_meta": { "io.modelcontextprotocol/protocolVersion": "2026-07-28" } });
    let r = call(&mut s, 2, "tools/list", meta);
    assert_eq!(r["result"]["tools"].as_array().unwrap().len(), 4);
    let bad = json!({ "_meta": { "io.modelcontextprotocol/protocolVersion": "2099-01-01" } });
    let r = call(&mut s, 3, "tools/list", bad);
    assert_eq!(r["error"]["code"], -32022);
}

#[test]
fn bad_input_gets_json_rpc_errors() {
    let (_, mut s) = server_with(&[], read_only());
    let r: Value = serde_json::from_str(&s.handle_line("{nope").unwrap()).unwrap();
    assert_eq!(r["error"]["code"], -32700);
    let r = call(&mut s, 1, "resources/list", json!({}));
    assert_eq!(r["error"]["code"], -32601);
    assert!(s.handle_line("   ").is_none());
}

#[test]
fn read_only_by_default_lists_no_write_tools_and_refuses_them() {
    let (fs, mut s) = server_with(&sample(), Policy::default());
    let r = call(&mut s, 1, "tools/list", json!({}));
    let names: Vec<_> = r["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        names,
        ["vault_search", "vault_read", "vault_links", "vault_list"]
    );
    let (err, msg) = tool(
        &mut s,
        "vault_inbox_create",
        json!({ "title": "x", "text": "y" }),
    );
    assert!(err && msg.as_str().unwrap().contains("writes are off"));
    assert!(
        !fs.exists(Path::new("/vault/Inbox"))
            || fs.list_dir(Path::new("/vault/Inbox")).unwrap().len() == 1
    );
}

#[test]
fn search_hides_secret_private_excluded_and_opted_out_notes() {
    let (_, mut s) = server_with(&sample(), read_only());
    let (err, data) = tool(&mut s, "vault_search", json!({ "query": "lyfeos" }));
    assert!(!err);
    let mut found = paths(&data["results"]);
    found.sort();
    assert_eq!(found, ["Projects/LyfeOS.md", "Roadmap.md"]);
}

#[test]
fn read_returns_text_and_hidden_notes_look_missing() {
    let (_, mut s) = server_with(&sample(), read_only());
    let (err, data) = tool(
        &mut s,
        "vault_read",
        json!({ "path": "Projects\\LyfeOS.md" }),
    );
    assert!(!err);
    assert_eq!(data["title"], "LyfeOS");
    assert!(data["text"].as_str().unwrap().contains("Windows apps"));
    for hidden in [
        "Keys.md",
        "Private/Diary.md",
        "Secret plans.md",
        "Health/Notes.md",
        "Opted out.md",
    ] {
        let (err, msg) = tool(&mut s, "vault_read", json!({ "path": hidden }));
        assert!(err, "{hidden} must be hidden");
        assert_eq!(msg, format!("not found: {hidden}"));
    }
    let (err, _) = tool(&mut s, "vault_read", json!({ "path": "../outside.md" }));
    assert!(err);
}

#[test]
fn links_follow_wikilinks_and_backlinks_without_leaking_hidden_targets() {
    let (_, mut s) = server_with(&sample(), read_only());
    let (_, data) = tool(
        &mut s,
        "vault_links",
        json!({ "path": "Projects/LyfeOS.md" }),
    );
    assert_eq!(paths(&data["outgoing"]), ["Roadmap.md", "null"]);
    assert_eq!(paths(&data["backlinks"]), ["Roadmap.md"]);
}

#[test]
fn list_filters_by_folder_and_hides_notes() {
    let (_, mut s) = server_with(&sample(), read_only());
    let (_, all) = tool(&mut s, "vault_list", json!({}));
    assert_eq!(all["total"], 3); // LyfeOS, Roadmap, Inbox/Existing
    let (_, projects) = tool(&mut s, "vault_list", json!({ "folder": "projects" }));
    assert_eq!(paths(&projects["notes"]), ["Projects/LyfeOS.md"]);
}

#[test]
fn edits_made_outside_are_picked_up_between_calls() {
    let (fs, mut s) = server_with(&sample(), read_only());
    fs.put_file_direct(
        Path::new("/vault/New idea.md"),
        b"# New idea\n\nzebra garden\n",
    );
    let (_, data) = tool(&mut s, "vault_search", json!({ "query": "zebra" }));
    assert_eq!(paths(&data["results"]), ["New idea.md"]);
    // A note that gains a secret disappears.
    fs.put_file_direct(
        Path::new("/vault/New idea.md"),
        b"# New idea\n\nzebra password: hunter2hunter2\n",
    );
    let (_, data) = tool(&mut s, "vault_search", json!({ "query": "zebra" }));
    assert!(data["results"].as_array().unwrap().is_empty());
}

#[test]
fn inbox_create_never_overwrites_and_records_the_agent() {
    let (fs, mut s) = server_with(&sample(), Policy::new(true, &[]));
    call(
        &mut s,
        1,
        "initialize",
        json!({ "clientInfo": { "name": "mistral-vibe" } }),
    );
    let (err, a) = tool(
        &mut s,
        "vault_inbox_create",
        json!({ "title": "Idea: cat sprite!", "text": "A pixel cat." }),
    );
    assert!(!err, "{a}");
    let (_, b) = tool(
        &mut s,
        "vault_inbox_create",
        json!({ "title": "Idea: cat sprite!", "text": "Second." }),
    );
    assert_eq!(a["created"], "Inbox/2025-12-21-agent-idea-cat-sprite.md");
    assert_eq!(b["created"], "Inbox/2025-12-21-agent-idea-cat-sprite-2.md");
    let first = String::from_utf8(
        fs.read_all(Path::new(
            "/vault/Inbox/2025-12-21-agent-idea-cat-sprite.md",
        ))
        .unwrap(),
    )
    .unwrap();
    assert!(
        first.contains("agent: \"mistral-vibe\"")
            && first.contains("created: 2025-12-21T16:30:00Z")
            && first.ends_with("A pixel cat.\n")
    );
    // Searchable right away.
    let (_, hits) = tool(&mut s, "vault_search", json!({ "query": "pixel" }));
    assert_eq!(
        paths(&hits["results"]),
        ["Inbox/2025-12-21-agent-idea-cat-sprite.md"]
    );
}

#[test]
fn inbox_append_keeps_text_and_only_works_in_inbox() {
    let (fs, mut s) = server_with(&sample(), Policy::new(true, &[]));
    let (err, _) = tool(
        &mut s,
        "vault_inbox_append",
        json!({ "path": "Inbox/Existing.md", "text": "second line" }),
    );
    assert!(!err);
    let text =
        String::from_utf8(fs.read_all(Path::new("/vault/Inbox/Existing.md")).unwrap()).unwrap();
    assert_eq!(text, "# Existing\n\nfirst line\nsecond line");
    let (err, msg) = tool(
        &mut s,
        "vault_inbox_append",
        json!({ "path": "Roadmap.md", "text": "x" }),
    );
    assert!(err && msg.as_str().unwrap().contains("Inbox/"));
    let (err, _) = tool(
        &mut s,
        "vault_inbox_append",
        json!({ "path": "Inbox/Missing.md", "text": "x" }),
    );
    assert!(err);
}

#[test]
fn excluding_inbox_blocks_writes() {
    let (_, mut s) = server_with(&sample(), Policy::new(true, &["inbox".to_string()]));
    let (err, msg) = tool(
        &mut s,
        "vault_inbox_create",
        json!({ "title": "x", "text": "y" }),
    );
    assert!(err && msg.as_str().unwrap().contains("excluded"));
}
