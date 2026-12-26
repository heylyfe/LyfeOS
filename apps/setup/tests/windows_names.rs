//! No program in the pack may be named like a program of Windows: tools made for
//! the Windows one (Windhawk mods, for example) would get into ours too.

use std::collections::BTreeSet;
use std::path::Path;

/// Every installer is called this, so Windows, people and our own documents
/// expect it. Its manifest keeps it from asking for admin rights.
const EXCEPT: &str = "setup.exe";

fn windows_names() -> BTreeSet<&'static str> {
    include_str!("../windows-exe-names.txt")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect()
}

#[test]
fn no_program_in_the_pack_is_named_like_one_of_windows() {
    let windows = windows_names();
    for known in ["explorer.exe", "notepad.exe", "calc.exe", EXCEPT] {
        assert!(windows.contains(known), "{known} is missing from the list");
    }
    let apps = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    // The main program of each app.
    let mut ours: Vec<String> = std::fs::read_dir(apps)
        .unwrap()
        .flat_map(|entry| {
            let dir = entry.unwrap().path();
            [dir.join("app"), dir]
        })
        .filter_map(|dir| std::fs::read(dir.join("setup-component.json")).ok())
        .map(|bytes| {
            let component: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            let exe = component["exe"].as_str().unwrap();
            exe.rsplit('/').next().unwrap().to_owned()
        })
        .collect();
    assert_eq!(ours.len(), 31, "one for each app of the pack: {ours:?}");
    // The helpers and Setup's own programs, as the pack script names them.
    let script = std::fs::read_to_string(apps.join("../scripts/build-pack.ps1")).unwrap();
    ours.extend(
        script
            .split('"')
            .filter(|part| part.ends_with(".exe") && !part.contains(['$', '\\', '/', ' ']))
            .map(str::to_owned),
    );
    assert!(ours.iter().any(|name| name == "launch.exe"));
    let clashes: Vec<&String> = ours
        .iter()
        .filter(|name| *name != EXCEPT && windows.contains(name.to_lowercase().as_str()))
        .collect();
    assert!(
        clashes.is_empty(),
        "named like Windows programs: {clashes:?}"
    );
}
