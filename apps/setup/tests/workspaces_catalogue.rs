use setup::{Catalogue, Component, CATALOGUE_FORMAT, CORE};

#[test]
fn workspaces_fragment_is_installable_by_setup() {
    let workspaces: Component =
        serde_json::from_str(include_str!("../../workspaces/app/setup-component.json")).unwrap();
    let core = Component {
        id: CORE.to_owned(),
        name: "Setup".to_owned(),
        depends: vec![],
        exe: Some("setup/setup.exe".to_owned()),
        features: vec![],
    };
    let catalogue = Catalogue {
        format: CATALOGUE_FORMAT.to_owned(),
        components: vec![core, workspaces],
    };
    let bytes = serde_json::to_vec(&catalogue).unwrap();
    let parsed = Catalogue::from_json(&bytes).unwrap();
    let component = parsed.get("workspaces").unwrap();
    assert_eq!(component.exe.as_deref(), Some("workspaces/workspaces.exe"));
    assert!(component.depends.is_empty());
    assert!(component.features.is_empty());
    assert_eq!(parsed.resolve(&["workspaces"]).unwrap().len(), 2);
}
