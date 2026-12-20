use packages_bench::model::{Approach, Operation};
use packages_bench::parse::{hash_rows, parse_output};
use std::fs;
use std::path::PathBuf;

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    fs::read_to_string(path).expect("fixture should be readable")
}

#[test]
fn parses_cli_installed_and_update_tables() {
    let listed = parse_output(
        Approach::Cli,
        Operation::ListInstalled,
        &fixture("cli-list.txt"),
    )
    .expect("list fixture should parse");
    assert_eq!(listed.rows.len(), 2);
    assert_eq!(listed.rows[0].id, "Microsoft.PowerShell");
    assert_eq!(listed.rows[0].current_version, "7.4.6");
    assert_eq!(listed.rows[0].available_version, "7.5.0");
    assert_eq!(listed.rows[0].source, "winget");

    let updates = parse_output(
        Approach::Cli,
        Operation::CheckUpdates,
        &fixture("cli-updates.txt"),
    )
    .expect("update fixture should parse");
    assert_eq!(updates.rows.len(), 2);
    assert_eq!(updates.rows[0].update_available, Some(true));
}

#[test]
fn parses_cli_search_show_and_help_proxy() {
    let search = parse_output(Approach::Cli, Operation::Search, &fixture("cli-search.txt"))
        .expect("search fixture should parse");
    assert_eq!(search.rows.len(), 1);
    assert_eq!(search.rows[0].available_version, "7.5.0");
    assert_eq!(search.rows[0].current_version, "");

    let show = parse_output(Approach::Cli, Operation::Show, &fixture("cli-show.txt"))
        .expect("show fixture should parse");
    assert_eq!(show.rows[0].id, "Microsoft.PowerShell");
    assert_eq!(show.rows[0].publisher, "Microsoft");
    assert_eq!(show.rows[0].available_version, "7.5.0");

    let help = parse_output(
        Approach::Cli,
        Operation::InstallStartup,
        &fixture("cli-help.txt"),
    )
    .expect("help fixture should parse");
    assert!(help.rows.is_empty());
    assert_eq!(help.proxy.as_deref(), Some("cli-help"));
}

#[test]
fn parses_structured_envelopes_and_filters_updates() {
    let parsed = parse_output(
        Approach::Com,
        Operation::Search,
        &fixture("structured.json"),
    )
    .expect("structured fixture should parse");
    assert_eq!(parsed.rows.len(), 2);
    assert_eq!(parsed.rows[0].publisher, "Microsoft");
    assert_eq!(parsed.detail.as_deref(), Some("fixture-structured"));

    let updates = parse_output(
        Approach::PowerShell,
        Operation::CheckUpdates,
        &fixture("structured-updates.json"),
    )
    .expect("update envelope should parse");
    assert_eq!(updates.rows.len(), 1);
    assert_eq!(updates.rows[0].id, "Microsoft.PowerShell");
}

#[test]
fn parses_rest_and_sqlite_shapes() {
    let rest = parse_output(
        Approach::Rest,
        Operation::Search,
        &fixture("rest-search.json"),
    )
    .expect("REST search fixture should parse");
    assert_eq!(rest.rows.len(), 1);
    assert_eq!(rest.rows[0].id, "Microsoft.PowerShell");
    assert_eq!(rest.rows[0].name, "Microsoft PowerShell");
    assert_eq!(rest.rows[0].publisher, "Microsoft");
    assert_eq!(rest.rows[0].available_version, "7.5.0");

    let show = parse_output(Approach::Rest, Operation::Show, &fixture("rest-show.json"))
        .expect("REST show fixture should parse");
    assert_eq!(show.rows[0].id, "Microsoft.PowerShell");
    assert_eq!(show.rows[0].name, "Microsoft PowerShell");
    assert_eq!(show.rows[0].publisher, "Microsoft");
    assert_eq!(show.rows[0].available_version, "7.5.0");

    let index = parse_output(
        Approach::Index,
        Operation::Search,
        &fixture("sqlite-search.json"),
    )
    .expect("SQLite JSON fixture should parse");
    assert_eq!(index.rows.len(), 1);
    assert_eq!(index.rows[0].source, "winget");
}

#[test]
fn rejects_ambiguous_or_incomplete_output() {
    assert!(parse_output(Approach::Cli, Operation::Search, "not a package table").is_err());
    assert!(parse_output(Approach::Com, Operation::Show, "{\"rows\":[]}").is_err());
    assert!(parse_output(
        Approach::PowerShell,
        Operation::CheckUpdates,
        "{\"rows\":[{\"id\":\"Example.Package\"}]}"
    )
    .is_err());
    assert!(parse_output(Approach::Rest, Operation::Search, "{}").is_err());
    assert!(parse_output(Approach::Cli, Operation::Show, "Found incomplete").is_err());
    assert!(parse_output(
        Approach::Com,
        Operation::Show,
        "{\"rows\":[{\"id\":\"Example.Package\"}]}"
    )
    .is_err());
}

#[test]
fn hashes_are_order_independent_and_sensitive_to_identity() {
    let parsed = parse_output(
        Approach::Com,
        Operation::Search,
        &fixture("structured.json"),
    )
    .expect("structured fixture should parse");
    let mut reversed = parsed.rows.clone();
    reversed.reverse();
    assert_eq!(parsed.result_hash, hash_rows(&reversed));
    let mut metadata_only = parsed.rows.clone();
    metadata_only[0].publisher = "Different metadata".to_owned();
    metadata_only[0].update_available = Some(false);
    assert_eq!(parsed.result_hash, hash_rows(&metadata_only));
    let mut changed = parsed.rows.clone();
    changed[0].available_version = "9.0.0".to_owned();
    assert_ne!(parsed.result_hash, hash_rows(&changed));
}
