use sandbox_core::policy::{NetworkPolicy, Profile};
use sandbox_core::tools::*;

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

#[test]
fn catalogue_ids_are_unique_and_permissive() {
    let ids: Vec<_> = catalogue().iter().map(|t| t.id).collect();
    let mut sorted = ids.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(ids.len(), sorted.len());
    for t in catalogue() {
        let l = t.licence.to_ascii_uppercase();
        assert!(!l.contains("GPL"), "{} must not be GPL/AGPL/LGPL", t.id);
        assert!(t.url.starts_with("https://github.com/"));
    }
}

#[test]
fn pins() {
    let bin = b"pretend binary";
    let pin = sha256_hex(bin);
    assert_eq!(pin.len(), 64);
    assert_eq!(
        verify_pin("ripgrep", bin, &pin.to_ascii_uppercase()),
        Ok(())
    );
    assert!(matches!(
        verify_pin("ripgrep", b"other", &pin),
        Err(ToolError::PinMismatch { .. })
    ));
    assert_eq!(
        verify_pin("ripgrep", bin, "abc"),
        Err(ToolError::BadPin("ripgrep".into()))
    );
    // Known vector: SHA-256 of the empty string.
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

#[test]
fn local_tools_run_without_network() {
    let p = Profile::standard("std", r"D:\w");
    assert_eq!(
        build_args(&p, "ripgrep", &args(&["-n", "TODO"]), 1).unwrap(),
        args(&["-n", "TODO"])
    );
}

#[test]
fn dangerous_flags_are_refused() {
    let p = Profile::standard("std", r"D:\w");
    assert!(matches!(
        build_args(&p, "ripgrep", &args(&["--pre=sh", "x"]), 1),
        Err(ToolError::ForbiddenArgument { .. })
    ));
    assert!(matches!(
        build_args(&p, "fd", &args(&["-x", "rm"]), 1),
        Err(ToolError::ForbiddenArgument { .. })
    ));
}

#[test]
fn obscura_gets_the_proxy_and_never_stealth() {
    let mut p = Profile::standard("std", r"D:\w");
    p.network = NetworkPolicy::Allowlist(vec!["docs.rs".into()]);
    p.tools.push("obscura".into());
    assert_eq!(
        build_args(&p, "obscura", &args(&["mcp"]), 47001).unwrap(),
        args(&["--proxy", "http://127.0.0.1:47001", "mcp"])
    );
    for bad in [
        "--stealth",
        "--allow-private-network",
        "--host=0.0.0.0",
        "--proxy",
        "--proxy=socks5://example.com:1080",
        "--identity=shop",
        "--v8-flags",
        "--http",
        "--platform=macos",
    ] {
        assert!(
            matches!(
                build_args(&p, "obscura", &args(&["mcp", bad]), 1),
                Err(ToolError::ForbiddenArgument { .. })
            ),
            "{bad}"
        );
    }
}

#[test]
fn network_tools_need_network_and_a_profile_entry() {
    let mut p = Profile::standard("std", r"D:\w");
    assert_eq!(
        build_args(&p, "obscura", &[], 1),
        Err(ToolError::NotInProfile("obscura".into()))
    );
    p.tools.push("obscura".into());
    assert_eq!(
        build_args(&p, "obscura", &[], 1),
        Err(ToolError::NeedsNetwork("obscura".into()))
    );
    assert_eq!(
        build_args(&p, "nope", &[], 1),
        Err(ToolError::UnknownTool("nope".into()))
    );
}

#[test]
fn filesystem_mcp_stays_read_only() {
    let mut p = Profile::standard("std", r"D:\w");
    p.tools.push("rust-mcp-filesystem".into());
    assert!(build_args(&p, "rust-mcp-filesystem", &args(&[r"D:\w"]), 1).is_ok());
    assert!(matches!(
        build_args(&p, "rust-mcp-filesystem", &args(&["--allow-write"]), 1),
        Err(ToolError::ForbiddenArgument { .. })
    ));
}
