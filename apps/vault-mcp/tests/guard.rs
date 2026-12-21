use std::collections::BTreeMap;
use vault_mcp::guard::{content_hidden, frontmatter_hidden, normalize_exclude, path_hidden};
use vault_mcp::slug;

#[test]
fn secret_looking_paths_are_hidden() {
    let ex = vec![normalize_exclude("Journal\\").unwrap()];
    for p in [
        "passwords.md",
        "Work/API-Keys.md",
        "private/a.md",
        "x/Secrets/b.md",
        "my .env notes.md",
        "Journal/day.md",
        "journal",
    ] {
        assert!(path_hidden(p, &ex), "{p}");
    }
    for p in [
        "Projects/LyfeOS.md",
        "Design tokens.md",
        "Journaling tips.md",
        "Privacy policy.md",
    ] {
        assert!(!path_hidden(p, &ex), "{p}");
    }
}

#[test]
fn credential_text_is_hidden() {
    for t in [
        "-----BEGIN OPENSSH PRIVATE KEY-----",
        "AKIAABCDEFGHIJKLMNOP",
        "key sk-ant-api03-abcdefghijklmnopqrstuv",
        "Password: correct-horse",
        "api_key = 1234567890ab",
    ] {
        assert!(content_hidden(t), "{t}");
    }
    for t in [
        "max_tokens: 2048",
        "the password is in my manager",
        "secret: true",
        "sk-short",
    ] {
        assert!(!content_hidden(t), "{t}");
    }
}

#[test]
fn frontmatter_opt_out() {
    let mut p = BTreeMap::new();
    assert!(!frontmatter_hidden(&p));
    p.insert("ai".into(), "False".into());
    assert!(frontmatter_hidden(&p));
    let mut p = BTreeMap::new();
    p.insert("private".into(), "true".into());
    assert!(frontmatter_hidden(&p));
}

#[test]
fn slugs_are_safe_file_names() {
    assert_eq!(slug("Idea: cat sprite!"), "idea-cat-sprite");
    assert_eq!(slug("../../etc"), "etc");
    assert_eq!(slug("???"), "note");
    assert_eq!(slug("Café déjà vu"), "café-déjà-vu");
}
