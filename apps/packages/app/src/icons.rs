//! Finds the icon of an app that is on this PC: the one that Windows' own list
//! of installed apps shows. The names there come from the makers.

/// An app from Windows' list, and where its icon is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub name: String,
    pub icon: String,
}

/// Which of `programs` WinGet means. `name` is what WinGet calls it, which can
/// be cut off with `…`, or one of its ids, such as `Mozilla.Firefox`.
pub fn find<'a>(programs: &'a [Program], name: &str) -> Option<&'a Program> {
    let cut = name.strip_suffix('…');
    let named = |program: &&Program| match cut {
        Some(start) => program.name.starts_with(start.trim_end()),
        None => program.name.eq_ignore_ascii_case(name),
    };
    programs.iter().find(named).or_else(|| {
        let (_, app) = name.split_once('.').filter(|_| !name.contains(' '))?;
        let (app, whole) = (letters(app), letters(name));
        let fits =
            |program: &&Program| starts(&program.name, &app) || starts(&program.name, &whole);
        // `Git` rather than `Git Extensions`.
        let found = programs.iter().filter(fits);
        found.min_by_key(|program| program.name.len())
    })
}

fn letters(text: &str) -> String {
    let letters = text.chars().filter(|c| c.is_alphanumeric());
    letters.flat_map(char::to_lowercase).collect()
}

/// Whether the first words of `name` are `wanted`: `Visual Studio Code (User)`
/// starts with `visualstudiocode`, and `GitHub Desktop` does not with `git`.
fn starts(name: &str, wanted: &str) -> bool {
    let mut start = String::new();
    let words = name.split(|c: char| !c.is_alphanumeric());
    !wanted.is_empty()
        && words.map(letters).any(|word| {
            start += &word;
            start == wanted
        })
}

/// `"C:\App\app.exe",0` is a file and the number of an icon in it.
pub fn place(icon: &str) -> (&str, i32) {
    let icon = icon.trim();
    let numbered = icon
        .rsplit_once(',')
        .and_then(|(file, number)| Some((file, number.trim().parse().ok()?)));
    let (file, number) = numbered.unwrap_or((icon, 0));
    (file.trim().trim_matches('"'), number)
}

/// Windows' list of installed apps: for this person, and for everyone.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn programs() -> Vec<Program> {
    use design_tokens::ui::win32::wide;
    use std::ptr::null_mut;
    use windows_sys::Win32::System::Registry as reg;
    const LISTS: [(reg::HKEY, &str); 3] = [
        (
            reg::HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            reg::HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            reg::HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
    ];
    let mut found = Vec::new();
    for (root, list) in LISTS {
        let mut key = null_mut();
        unsafe {
            if reg::RegOpenKeyExW(root, wide(list).as_ptr(), 0, reg::KEY_READ, &mut key) != 0 {
                continue;
            }
        }
        for index in 0.. {
            // A key's name has at most 255 letters.
            let (mut app, mut length) = ([0_u16; 256], 256);
            let (no, none) = (std::ptr::null(), null_mut());
            let code = unsafe {
                let app = app.as_mut_ptr();
                reg::RegEnumKeyExW(
                    key,
                    index,
                    app,
                    &mut length,
                    no,
                    none,
                    null_mut(),
                    null_mut(),
                )
            };
            if code != 0 {
                break;
            }
            let text = |name: &str| {
                let mut text = [0_u16; 1024];
                let mut size = size_of_val(&text) as u32;
                // This also fills in names such as %ProgramFiles%.
                let (how, to) = (reg::RRF_RT_REG_SZ, text.as_mut_ptr().cast());
                let name = wide(name);
                let (app, name) = (app.as_ptr(), name.as_ptr());
                let code =
                    unsafe { reg::RegGetValueW(key, app, name, how, null_mut(), to, &mut size) };
                let length = (size as usize / 2).saturating_sub(1);
                (code == 0).then(|| String::from_utf16_lossy(&text[..length]))
            };
            if let (Some(name), Some(icon)) = (text("DisplayName"), text("DisplayIcon")) {
                // Only what is on this PC, never from another one.
                if !icon.trim_start_matches('"').starts_with(r"\\") {
                    found.push(Program { name, icon });
                }
            }
        }
        unsafe { reg::RegCloseKey(key) };
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_app_that_winget_means() {
        let names = [
            "GitHub Desktop",
            "Git Extensions",
            "Git",
            "Mozilla Firefox (x64 en-US)",
            "Microsoft Visual Studio Code (User)",
            "VLC media player",
        ];
        let programs = names.map(|name| Program {
            name: name.into(),
            icon: String::new(),
        });
        let find = |name| find(&programs, name).map(|program| program.name.as_str());
        assert_eq!(find("VLC media player"), Some("VLC media player"));
        assert_eq!(find("Microsoft Visual Stu…"), Some(names[4]));
        assert_eq!(find("Git.Git"), Some("Git"));
        assert_eq!(find("Mozilla.Firefox"), Some(names[3]));
        assert_eq!(find("Microsoft.VisualStudioCode"), Some(names[4]));
        assert_eq!(find("VideoLAN.VLC"), Some("VLC media player"));
        assert_eq!(find("Some.Other"), None);
        assert_eq!(find("Old Game 2.0"), None);
    }

    #[test]
    fn reads_where_an_icon_is() {
        assert_eq!(place(r#""C:\A, B\a.exe",-3"#), (r"C:\A, B\a.exe", -3));
        assert_eq!(place(r"C:\A\a.exe,0"), (r"C:\A\a.exe", 0));
        assert_eq!(place(r"C:\A, B\a.ico"), (r"C:\A, B\a.ico", 0));
    }
}
