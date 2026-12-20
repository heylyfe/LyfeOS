use packages::winget::{
    parse_list_output, parse_operation_output, parse_search_output, parse_show_output,
};
use packages::{CommandOutput, Operation, OperationStatus};

const LIST: &str = include_str!("fixtures/winget/list.txt");
const SEARCH: &str = include_str!("fixtures/winget/search.txt");
const SHOW: &str = include_str!("fixtures/winget/show.txt");
const INSTALL: &str = include_str!("fixtures/winget/install.txt");
const UNINSTALL: &str = include_str!("fixtures/winget/uninstall.txt");
const EMPTY: &str = include_str!("fixtures/winget/empty.txt");

#[test]
fn parses_recorded_list_output() {
    let packages = parse_list_output(LIST).expect("list fixture");

    assert_eq!(packages.len(), 1);
    assert_eq!(packages[0].name, "Google Chrome");
    assert_eq!(packages[0].id, "Google.Chrome");
    assert_eq!(packages[0].version.as_deref(), Some("93.0.4577.63"));
    assert_eq!(
        packages[0].available_version.as_deref(),
        Some("93.0.4577.82")
    );
    assert_eq!(packages[0].source, "winget");
}

#[test]
fn parses_recorded_search_output_and_versions_with_spaces() {
    let packages = parse_search_output(SEARCH).expect("search fixture");

    assert_eq!(packages.len(), 3);
    assert_eq!(packages[0].id, "Microsoft.VisualStudioCode.Insiders");
    assert_eq!(packages[1].name, "Microsoft Visual Studio Code");
    assert_eq!(packages[2].version.as_deref(), Some("17.0.0 Preview 2.1"));
    assert!(packages.iter().all(|package| package.source == "winget"));
}

#[test]
fn parses_recorded_show_output() {
    let details = parse_show_output(SHOW).expect("show fixture");

    assert_eq!(details.package.id, "Microsoft.VisualStudioCode");
    assert_eq!(details.package.name, "Microsoft Visual Studio Code");
    assert_eq!(
        details.package.publisher.as_deref(),
        Some("Microsoft Corporation")
    );
    assert_eq!(details.package.version.as_deref(), Some("1.60.1"));
    assert_eq!(details.license.as_deref(), Some("MIT"));
    assert_eq!(details.installer_type.as_deref(), Some("Inno"));
    assert_eq!(
        details.installer_sha256.as_deref(),
        Some("a0bc105051d28209b506d8d9ddf57ee4c53ff90236df4faebd05f9b50e07c5c4")
    );
}

#[test]
fn parses_synthetic_dependency_sections_using_the_recorded_format() {
    let output = r#"Found Contoso Editor [Contoso.Editor]
Version: 2.4.1
Publisher: Contoso Ltd.
Installer:
  Type: Exe
  Dependencies:
    - Windows Feature:
        Hyper-V
    - Package:
        Contoso.Runtime
"#;

    let details = parse_show_output(output).expect("dependency output");
    assert_eq!(
        details.dependencies,
        vec![
            "Windows Feature: Hyper-V".to_owned(),
            "Package: Contoso.Runtime".to_owned()
        ]
    );
}

#[test]
fn parses_recorded_install_and_uninstall_results() {
    let install = parse_operation_output(
        Operation::Install,
        "JetBrains.Toolbox",
        "1.21.9712",
        &CommandOutput::new(true, Some(0), INSTALL.to_owned(), String::new()),
    );
    assert_eq!(install.status, OperationStatus::ReportedSuccess);
    assert_eq!(install.message, "Successfully installed");

    let uninstall = parse_operation_output(
        Operation::Uninstall,
        "JetBrains.Toolbox",
        "1.21.9712",
        &CommandOutput::new(true, Some(0), UNINSTALL.to_owned(), String::new()),
    );
    assert_eq!(uninstall.status, OperationStatus::ReportedSuccess);
    assert_eq!(uninstall.message, "Successfully uninstalled");
}

#[test]
fn operation_exit_without_a_success_marker_is_unknown() {
    let report = parse_operation_output(
        Operation::Install,
        "Contoso.Editor",
        "2.4.1",
        &CommandOutput::new(
            true,
            Some(0),
            "Starting package install ...".to_owned(),
            String::new(),
        ),
    );

    assert_eq!(report.status, OperationStatus::Unknown);
}

#[test]
fn failed_operation_uses_the_failure_status() {
    let report = parse_operation_output(
        Operation::Uninstall,
        "Contoso.Editor",
        "2.4.1",
        &CommandOutput::new(false, Some(1), String::new(), "Installer failed".to_owned()),
    );

    assert_eq!(report.status, OperationStatus::ReportedFailure);
    assert_eq!(report.message, "Installer failed");
    assert_eq!(report.exit_code, Some(1));
}

#[test]
fn parses_empty_results_and_rejects_malformed_output() {
    assert!(parse_search_output(EMPTY).expect("empty result").is_empty());
    assert!(parse_list_output("not a package table").is_err());
    assert!(parse_show_output(
        "Found One [Contoso.One]\nVersion: 1\nFound Two [Contoso.Two]\nVersion: 2\n"
    )
    .is_err());
}

fn list_table(version: &str, available: &str) -> String {
    format!(
        "{:<21}{:<21}{:<16}{:<16}{}\n{:-<90}\n{:<21}{:<21}{:<16}{:<16}{}\n",
        "Name",
        "Id",
        "Version",
        "Available",
        "Source",
        "",
        "Git",
        "Git.Git",
        version,
        available,
        "winget"
    )
}

#[test]
fn missing_available_version_does_not_shift_the_source_column() {
    let packages =
        parse_list_output(&list_table("2.33.0.2", "")).expect("missing available version");

    assert_eq!(packages.len(), 1);
    assert_eq!(packages[0].id, "Git.Git");
    assert_eq!(packages[0].version.as_deref(), Some("2.33.0.2"));
    assert_eq!(packages[0].available_version, None);
    assert_eq!(packages[0].source, "winget");
}

#[test]
fn missing_version_does_not_shift_the_available_column() {
    let packages =
        parse_list_output(&list_table("", "2.33.0.2")).expect("missing installed version");

    assert_eq!(packages.len(), 1);
    assert_eq!(packages[0].version, None);
    assert_eq!(packages[0].available_version.as_deref(), Some("2.33.0.2"));
    assert_eq!(packages[0].source, "winget");
}

#[test]
fn misaligned_table_values_are_rejected() {
    let output = "Name                 Id                   Version         Available         Source\n----------------------------------------------------------------------------------\nGit                  Git.Git              2.33.0.2                        winget\n";

    assert!(parse_list_output(output).is_err());
}

#[test]
fn non_ascii_names_and_truncation_ellipsis_keep_columns_aligned() {
    // winget aligns columns by character, and truncates long names with "…"
    // (3 bytes in UTF-8). Byte offsets would push the Id into the Name column.
    let output = "Name                Id                  Version     Available   Source\n-----------------------------------------------------------------------\nMicrosoft Visual C… Microsoft.VCRedist  14.38       14.40       winget\nCafé Désign         Cafe.Design         1.0                     winget\n";

    let packages = parse_list_output(output).expect("non-ASCII rows");

    assert_eq!(packages.len(), 2);
    assert_eq!(packages[0].name, "Microsoft Visual C…");
    assert_eq!(packages[0].id, "Microsoft.VCRedist");
    assert_eq!(packages[0].available_version.as_deref(), Some("14.40"));
    assert_eq!(packages[1].name, "Café Désign");
    assert_eq!(packages[1].id, "Cafe.Design");
    assert_eq!(packages[1].available_version, None);
    assert_eq!(packages[1].source, "winget");
}
