use setup::{Component, FeatureKind};

#[test]
fn helper_starts_with_windows_only_when_chosen_and_control_centre_never() {
    let helper: Component =
        serde_json::from_str(include_str!("../../helper/setup-component.json")).unwrap();
    assert_eq!(helper.id, "helper");
    assert_eq!(helper.exe.as_deref(), Some("helper/helper.exe"));
    assert!(matches!(helper.features[0].kind, FeatureKind::Startup));

    let centre: Component =
        serde_json::from_str(include_str!("../../control-centre/setup-component.json")).unwrap();
    assert_eq!(centre.id, "control-centre");
    assert_eq!(
        centre.exe.as_deref(),
        Some("control-centre/control-centre.exe")
    );
    assert!(centre.features.is_empty());
}

#[test]
fn session_starts_with_windows_only_when_chosen_and_nothing_needs_it() {
    let session: Component =
        serde_json::from_str(include_str!("../../session/setup-component.json")).unwrap();
    assert_eq!(session.id, "session");
    assert_eq!(session.exe.as_deref(), Some("session/session.exe"));
    assert!(matches!(session.features[0].kind, FeatureKind::Startup));

    for app in [
        include_str!("../../helper/setup-component.json"),
        include_str!("../../launcher/setup-component.json"),
    ] {
        let app: Component = serde_json::from_str(app).unwrap();
        assert!(app.depends.is_empty());
    }
}
