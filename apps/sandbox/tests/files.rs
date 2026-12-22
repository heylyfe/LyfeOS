use sandbox_core::files::Places;

fn places() -> Places {
    Places {
        home: r"C:\Users\Mia".into(),
        system: vec![r"C:\Windows".into(), r"C:\Program Files".into()],
    }
}

#[test]
fn folders_that_would_give_away_too_much_are_refused() {
    for wide in [
        r"C:\",
        r"D:\",
        r"\\?\D:\",
        r"C:\Users",
        r"C:\users\mia\",
        r"\\?\C:\Users\Mia",
        r"C:\Users\Mia\AppData",
        r"C:\Users\Mia\AppData\Roaming",
        r"C:\Windows\Temp",
        r"C:\Program Files\App",
        r"\\server\share\work",
        r"\\?\UNC\server\share\work",
        "",
    ] {
        assert!(places().too_wide(wide).is_some(), "{wide}");
    }
    for fine in [
        r"D:\work",
        r"\\?\D:\work",
        r"C:\Users\Mia\Documents",
        r"C:\Users\Miami",
        r"C:\Users\Mia\AppData\Local\Tool",
    ] {
        assert_eq!(places().too_wide(fine), None, "{fine}");
    }
}

#[test]
fn a_program_gets_its_own_folder_but_never_a_shared_one() {
    for (program, access) in [
        (r"D:\tools\a\a.exe", Some(r"D:\tools\a")),
        (r"D:\a.exe", Some(r"D:\a.exe")),
        (r"C:\Users\Mia\a.exe", Some(r"C:\Users\Mia\a.exe")),
        (
            r"\\?\C:\Users\Mia\Downloads\a.exe",
            Some(r"\\?\C:\Users\Mia\Downloads\a.exe"),
        ),
        (
            r"C:\Users\Mia\OneDrive\Desktop\a.exe",
            Some(r"C:\Users\Mia\OneDrive\Desktop\a.exe"),
        ),
        (
            r"C:\Users\Mia\Downloads\tool\a.exe",
            Some(r"C:\Users\Mia\Downloads\tool"),
        ),
        (
            r"C:\Users\Mia\AppData\Local\Programs\A\a.exe",
            Some(r"C:\Users\Mia\AppData\Local\Programs\A"),
        ),
        (r"C:\Program Files\A\a.exe", None),
        (r"c:\windows\system32\notepad.exe", None),
    ] {
        assert_eq!(places().program_access(program), access, "{program}");
    }
}
