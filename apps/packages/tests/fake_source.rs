use packages::{
    ConsentApproval, ConsentDecision, ConsentError, ConsentPrompt, FakeSource, Operation,
    OperationStatus, Package, PackageDetails, SourceAdapter, SourceError,
};

fn details() -> PackageDetails {
    let mut package = Package::new(
        "Contoso.Editor".to_owned(),
        "Contoso Editor".to_owned(),
        "fake".to_owned(),
    );
    package.publisher = Some("Contoso Ltd.".to_owned());
    package.version = Some("2.4.1".to_owned());
    package.available_version = Some("2.4.1".to_owned());
    let mut details = PackageDetails::new(package);
    details.dependencies = vec!["Package: Contoso.Runtime".to_owned()];
    details.download_size_bytes = Some(1_024);
    details.installed_size_bytes = Some(2_048);
    details.requires_elevation = Some(false);
    details
}

fn approval(details: &PackageDetails, operation: Operation) -> ConsentDecision {
    let prompt = match operation {
        Operation::Install => ConsentPrompt::for_install(details),
        Operation::Uninstall => ConsentPrompt::for_uninstall(details),
        Operation::Update => unreachable!("update prompts are built by update plans"),
    }
    .expect("consent prompt");
    ConsentDecision::Approved(ConsentApproval::new(prompt, true, true))
}

#[test]
fn fake_source_lists_searches_and_shows_packages() {
    let mut source = FakeSource::new(vec![details()]);
    source.set_installed("Contoso.Editor", true);

    assert_eq!(source.source(), "fake");
    assert_eq!(source.list().expect("list").len(), 1);
    assert_eq!(source.search("contoso").expect("search").len(), 1);
    assert!(source.search("missing").expect("empty search").is_empty());
    assert_eq!(
        source
            .show("Contoso.Editor")
            .expect("show")
            .package
            .publisher
            .as_deref(),
        Some("Contoso Ltd.")
    );
}

#[test]
fn fake_source_denies_missing_or_mismatched_consent() {
    let mut source = FakeSource::new(vec![details()]);

    let error = source
        .install(details(), ConsentDecision::Denied)
        .expect_err("denied install");
    assert!(matches!(error, SourceError::Consent(ConsentError::Denied)));
    assert!(!source.is_installed("Contoso.Editor"));
    assert!(source.operations().is_empty());

    let mut changed = details();
    changed.package.version = Some("9.9.9".to_owned());
    changed.package.available_version = Some("9.9.9".to_owned());
    let error = source
        .install(details(), approval(&changed, Operation::Install))
        .expect_err("mismatched install");
    assert!(matches!(
        error,
        SourceError::Consent(ConsentError::PromptMismatch)
    ));
    assert!(!source.is_installed("Contoso.Editor"));
    assert!(source.operations().is_empty());
}

#[test]
fn fake_source_installs_and_uninstalls_after_consent() {
    let mut source = FakeSource::new(vec![details()]);

    let installed = source
        .install(details(), approval(&details(), Operation::Install))
        .expect("install");
    assert_eq!(installed.status, OperationStatus::ReportedSuccess);
    assert!(source.is_installed("Contoso.Editor"));
    assert_eq!(source.list().expect("installed list").len(), 1);

    let uninstalled = source
        .uninstall(details(), approval(&details(), Operation::Uninstall))
        .expect("uninstall");
    assert_eq!(uninstalled.status, OperationStatus::ReportedSuccess);
    assert!(!source.is_installed("Contoso.Editor"));
    assert!(source.list().expect("empty list").is_empty());
    assert_eq!(source.operations().len(), 2);
}
