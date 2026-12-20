use packages::consent::{verify_consent, LARGE_DOWNLOAD_BYTES, LARGE_INSTALL_BYTES};
use packages::{
    ConsentApproval, ConsentDecision, ConsentError, ConsentPrompt, Package, PackageDetails,
};

fn details() -> PackageDetails {
    let mut package = Package::new(
        "Contoso.Editor".to_owned(),
        "Contoso Editor".to_owned(),
        "winget".to_owned(),
    );
    package.publisher = Some("Contoso Ltd.".to_owned());
    package.version = Some("2.4.1".to_owned());
    let mut details = PackageDetails::new(package);
    details.dependencies = vec![
        "Package: Contoso.Runtime".to_owned(),
        "Windows Feature: Hyper-V".to_owned(),
    ];
    details.installer_type = Some("Inno".to_owned());
    details.download_size_bytes = Some(1_000);
    details.installed_size_bytes = Some(2_000);
    details.requires_elevation = Some(false);
    details
}

#[test]
fn prompt_contains_publisher_source_version_and_dependencies() {
    let prompt = ConsentPrompt::for_install(&details()).expect("prompt");

    assert_eq!(prompt.publisher, "Contoso Ltd.");
    assert_eq!(prompt.source, "winget");
    assert_eq!(prompt.version, "2.4.1");
    assert_eq!(
        prompt.dependencies,
        vec![
            "Package: Contoso.Runtime".to_owned(),
            "Windows Feature: Hyper-V".to_owned()
        ]
    );
    assert!(!prompt.requires_large_consent());
    assert!(!prompt.requires_privileged_consent());
}

#[test]
fn unknown_size_and_privilege_require_separate_acknowledgements() {
    let mut details = details();
    details.download_size_bytes = None;
    details.installed_size_bytes = None;
    details.requires_elevation = None;
    let prompt = ConsentPrompt::for_install(&details).expect("prompt");
    assert!(prompt.requires_large_consent());
    assert!(prompt.requires_privileged_consent());

    let decision = ConsentDecision::Approved(ConsentApproval::new(prompt.clone(), false, false));
    assert_eq!(
        verify_consent(&prompt, &decision),
        Err(ConsentError::MissingLargeAcknowledgement)
    );

    let decision = ConsentDecision::Approved(ConsentApproval::new(prompt.clone(), true, false));
    assert_eq!(
        verify_consent(&prompt, &decision),
        Err(ConsentError::MissingPrivilegedAcknowledgement)
    );

    let decision = ConsentDecision::Approved(ConsentApproval::new(prompt.clone(), true, true));
    assert_eq!(verify_consent(&prompt, &decision), Ok(()));
}

#[test]
fn changed_prompt_invalidates_approval() {
    let prompt = ConsentPrompt::for_install(&details()).expect("prompt");
    let mut changed = prompt.clone();
    changed.version = "9.0.0".to_owned();
    let decision = ConsentDecision::Approved(ConsentApproval::new(changed, true, true));

    assert_eq!(
        verify_consent(&prompt, &decision),
        Err(ConsentError::PromptMismatch)
    );
}

#[test]
fn large_thresholds_are_explicit() {
    let mut details = details();
    details.download_size_bytes = Some(LARGE_DOWNLOAD_BYTES);
    details.installed_size_bytes = Some(0);
    assert!(ConsentPrompt::for_install(&details)
        .expect("download threshold")
        .requires_large_consent());

    details.download_size_bytes = Some(0);
    details.installed_size_bytes = Some(LARGE_INSTALL_BYTES);
    assert!(ConsentPrompt::for_install(&details)
        .expect("install threshold")
        .requires_large_consent());
}
