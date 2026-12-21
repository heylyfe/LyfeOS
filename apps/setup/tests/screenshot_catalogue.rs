use setup::{Catalogue, Component, FeatureKind, CATALOGUE_FORMAT, CORE};

#[test]
fn screenshot_fragment_merges_with_optional_startup() {
    let screenshot: Component =
        serde_json::from_str(include_str!("../../screenshot/setup-component.json")).unwrap();
    let core = Component {
        id: CORE.to_owned(),
        name: "Setup".to_owned(),
        depends: vec![],
        exe: Some("setup/setup.exe".to_owned()),
        features: vec![],
    };
    let catalogue = Catalogue {
        format: CATALOGUE_FORMAT.to_owned(),
        components: vec![core, screenshot],
    };
    let bytes = serde_json::to_vec(&catalogue).unwrap();
    let parsed = Catalogue::from_json(&bytes).unwrap();
    let component = parsed.get("screenshot").unwrap();
    assert_eq!(component.exe.as_deref(), Some("screenshot/screenshot.exe"));
    assert_eq!(component.features.len(), 1);
    assert_eq!(component.features[0].id, "startup");
    assert!(matches!(component.features[0].kind, FeatureKind::Startup));
}
