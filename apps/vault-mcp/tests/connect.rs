use std::fs;
use std::path::PathBuf;
use vault_mcp::connect::*;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("vault-mcp-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn claude_config_keeps_other_servers_backs_up_and_reverses() {
    let dir = temp("claude");
    let cfg = dir.join("claude_desktop_config.json");
    let original = r#"{"mcpServers":{"other":{"command":"x"}},"theme":"dark"}"#;
    fs::write(&cfg, original).unwrap();
    let exe = PathBuf::from(r"C:\Users\Marie\LyfeOS\lyfeos-vault-mcp.exe");
    let out = add_json_client(&cfg, &exe).unwrap();
    assert!(matches!(out, Outcome::Added { backup: Some(_) }));
    let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&cfg).unwrap()).unwrap();
    assert_eq!(v["mcpServers"]["other"]["command"], "x");
    assert_eq!(v["theme"], "dark");
    assert_eq!(
        v["mcpServers"][ENTRY]["command"],
        exe.to_string_lossy().as_ref()
    );
    assert_eq!(
        fs::read_to_string(dir.join("claude_desktop_config.json.lyfeos-backup")).unwrap(),
        original
    );
    assert_eq!(
        add_json_client(&cfg, &exe).unwrap(),
        Outcome::AlreadyConnected
    );
    assert!(matches!(
        remove_json_client(&cfg).unwrap(),
        Outcome::Removed { .. }
    ));
    let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&cfg).unwrap()).unwrap();
    assert!(v["mcpServers"].get(ENTRY).is_none());
    assert!(dir
        .join("claude_desktop_config.json.lyfeos-backup-2")
        .exists());
    assert_eq!(remove_json_client(&cfg).unwrap(), Outcome::NotConnected);
}

#[test]
fn claude_config_missing_is_created_and_invalid_is_left_alone() {
    let dir = temp("claude-new");
    let cfg = dir.join("sub/claude_desktop_config.json");
    assert_eq!(
        add_json_client(&cfg, &PathBuf::from("/x")).unwrap(),
        Outcome::Added { backup: None }
    );
    let bad = dir.join("bad.json");
    fs::write(&bad, "{ not json").unwrap();
    assert!(add_json_client(&bad, &PathBuf::from("/x")).is_err());
    assert_eq!(fs::read_to_string(&bad).unwrap(), "{ not json");
}

#[test]
fn vibe_block_is_added_once_and_removed_cleanly() {
    let dir = temp("vibe");
    let cfg = dir.join("config.toml");
    let original = "active_model = \"devstral\"\n";
    fs::write(&cfg, original).unwrap();
    let exe = PathBuf::from(r"C:\Tools\lyfeos-vault-mcp.exe");
    assert!(matches!(
        add_vibe(&cfg, &exe).unwrap(),
        Outcome::Added { backup: Some(_) }
    ));
    let text = fs::read_to_string(&cfg).unwrap();
    assert!(text.starts_with(original));
    assert!(text.contains(r"command = 'C:\Tools\lyfeos-vault-mcp.exe'"));
    assert!(text.contains("transport = \"stdio\""));
    assert_eq!(add_vibe(&cfg, &exe).unwrap(), Outcome::AlreadyConnected);
    assert!(matches!(
        remove_vibe(&cfg).unwrap(),
        Outcome::Removed { .. }
    ));
    assert_eq!(fs::read_to_string(&cfg).unwrap(), original);
}

#[test]
fn hand_written_vibe_entry_is_not_touched() {
    let dir = temp("vibe-hand");
    let cfg = dir.join("config.toml");
    fs::write(&cfg, "[[mcp_servers]]\nname = \"lyfeos_vault\"\n").unwrap();
    assert!(add_vibe(&cfg, &PathBuf::from("/x")).is_err());
}

#[test]
fn snippets_are_valid() {
    let exe = PathBuf::from(r"C:\a b\lyfeos-vault-mcp.exe");
    let v: serde_json::Value = serde_json::from_str(&json_snippet(&exe)).unwrap();
    assert_eq!(
        v["mcpServers"][ENTRY]["command"],
        r"C:\a b\lyfeos-vault-mcp.exe"
    );
    assert!(vibe_snippet(&exe).contains(r"'C:\a b\lyfeos-vault-mcp.exe'"));
}
