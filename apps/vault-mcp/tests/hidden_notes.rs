//! Notes the owner meant to hide, written the ways people really write them.

use notepad::fake::FakeFs;
use notepad::vault::Vault;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use vault_mcp::guard::{content_hidden, exclude_problem};
use vault_mcp::{Policy, Server};

/// Every path an agent can list, with this exclude list.
fn visible(files: &[(&str, &str)], exclude: &[&str]) -> Vec<String> {
    let fs = Arc::new(FakeFs::new());
    for (rel, text) in files {
        fs.put_file_direct(&Path::new("/vault").join(rel), text.as_bytes());
    }
    let vault = Vault::open(fs.clone(), Path::new("/vault"), Path::new("/cache")).unwrap();
    let exclude: Vec<String> = exclude.iter().map(|e| e.to_string()).collect();
    let mut server = Server::new(vault, fs, Policy::new(false, &exclude));
    let line = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": "vault_list", "arguments": {} } });
    let reply: Value =
        serde_json::from_str(&server.handle_line(&line.to_string()).unwrap()).unwrap();
    reply["result"]["structuredContent"]["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["path"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn private_front_matter_hides_however_it_is_written() {
    for front in [
        "---\nPrivate: true\n---\n",
        "---\nprivate: yes\n---\n",
        "---\nprivate: true # keep out\n---\n",
        "---\nAI: no\n---\n",
        "---\nai: off\n---\n",
        "\u{feff}---\nprivate: true\n---\n",
    ] {
        let text = format!("{front}# Diary\n");
        assert!(visible(&[("Diary.md", &text)], &[]).is_empty(), "{front:?}");
    }
    let open = "---\nprivate: false\nai: true\n---\n# Plan\n";
    assert_eq!(visible(&[("Plan.md", open)], &[]), ["Plan.md"]);
}

#[test]
fn exclude_entries_hide_however_they_are_written() {
    let files = [("Journal/Day.md", "# Day\n"), ("Plan.md", "# Plan\n")];
    for entry in [
        "Journal",
        "./Journal",
        "Journal/*",
        "Journal/**",
        "Journal/Day",
        "Journal/Day.md",
    ] {
        assert_eq!(visible(&files, &[entry]), ["Plan.md"], "{entry}");
    }
}

#[test]
fn exclude_entries_that_can_never_match_are_reported() {
    for entry in [
        r"C:\Users\me\Documents\LyfeOS Notes\Journal",
        "../Journal",
        "Jour*l",
    ] {
        assert!(exclude_problem(entry).is_some(), "{entry}");
    }
    for entry in ["Journal", r"Journal\2026\", "Journal/**", "Day.md"] {
        assert!(exclude_problem(entry).is_none(), "{entry}");
    }
}

#[test]
fn credentials_are_hidden_in_common_layouts() {
    for text in [
        "MISTRAL_API_KEY=abcdefgh12345678",
        "DB_PASSWORD=hunter2hunter2",
        r#""password": "hunter2hunter2""#,
        "**Password:** hunter2hunter2",
        "Mot de passe : chaton-violet",
        "mdp: chaton-violet",
    ] {
        assert!(content_hidden(text), "{text}");
    }
    for text in ["max_tokens: 2048", "le mot de passe est dans mon coffre"] {
        assert!(!content_hidden(text), "{text}");
    }
}
