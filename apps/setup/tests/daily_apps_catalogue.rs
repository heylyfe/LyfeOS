use setup::Component;

#[test]
fn daily_app_fragments_are_independent_per_user_components() {
    for (json, id, name, exe) in [
        (
            include_str!("../../calculator/setup-component.json"),
            "calculator",
            "Calculator",
            "calculator/calculator-app.exe",
        ),
        (
            include_str!("../../clock/setup-component.json"),
            "clock",
            "Clock",
            "clock/clock.exe",
        ),
        (
            include_str!("../../notes/setup-component.json"),
            "notes",
            "Notes",
            "notes/notes.exe",
        ),
        (
            include_str!("../../calendar/setup-component.json"),
            "calendar",
            "Calendar",
            "calendar/calendar.exe",
        ),
    ] {
        let component: Component = serde_json::from_str(json).unwrap();
        assert_eq!(component.id, id);
        assert_eq!(component.name, name);
        assert_eq!(component.exe.as_deref(), Some(exe));
        assert!(component.depends.is_empty());
        assert!(component.features.is_empty());
    }
}
