use setup::Component;

#[test]
fn sketch_fragment_is_an_app_only_per_user_component() {
    let component: Component =
        serde_json::from_str(include_str!("../../sketch/setup-component.json")).unwrap();
    assert_eq!(component.id, "sketch");
    assert_eq!(component.name, "Sketch");
    assert_eq!(component.exe.as_deref(), Some("sketch/sketch.exe"));
    assert!(component.depends.is_empty());
    assert!(component.features.is_empty());
}
