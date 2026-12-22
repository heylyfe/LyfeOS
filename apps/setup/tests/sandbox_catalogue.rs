use setup::Component;

#[test]
fn sandbox_is_an_independent_per_user_component() {
    let component: Component =
        serde_json::from_str(include_str!("../../sandbox/setup-component.json")).unwrap();
    assert_eq!(component.id, "sandbox");
    assert_eq!(component.name, "Sandbox");
    assert_eq!(component.exe.as_deref(), Some("sandbox/sandbox.exe"));
    assert!(component.depends.is_empty());
    assert!(component.features.is_empty());
}
