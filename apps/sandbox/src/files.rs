//! Which folders a contained program may be given. Works on the text of
//! Windows paths, so the rules are tested on any OS.

/// Path parts in lower case, without the `\\?\` that Windows puts in front.
fn parts(path: &str) -> Vec<String> {
    path.strip_prefix(r"\\?\")
        .unwrap_or(path)
        .split(['\\', '/'])
        .filter(|part| !part.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn inside(path: &[String], folder: &str) -> bool {
    let folder = parts(folder);
    !folder.is_empty() && path.starts_with(&folder)
}

/// The places these rules turn on.
pub struct Places {
    /// The person's own folder, `C:\Users\name`.
    pub home: String,
    /// Windows and Program Files: every container can read there already.
    pub system: Vec<String>,
}

impl Places {
    /// `AppData`, `AppData\Local` and the like: the data of all programs.
    fn all_app_data(&self, path: &[String]) -> bool {
        let home = parts(&self.home).len();
        inside(path, &format!(r"{}\AppData", self.home)) && path.len() <= home + 2
    }

    /// Why a program must not be let into this folder, if so.
    pub fn too_wide(&self, folder: &str) -> Option<&'static str> {
        let path = parts(folder);
        if folder.starts_with(r"\\?\UNC\")
            || (folder.starts_with(r"\\") && !folder.starts_with(r"\\?\"))
        {
            Some("Files on a network folder cannot be protected. Choose a folder on this PC.")
        } else if path.len() <= 1 {
            Some("That is a whole drive. Choose a folder in it.")
        } else if parts(&self.home).starts_with(&path) {
            Some("All your files are in that folder. Choose a smaller one.")
        } else if self.all_app_data(&path) {
            Some("Your other programs keep their data in that folder. Choose a smaller one.")
        } else if self.system.iter().any(|system| inside(&path, system)) {
            Some("That folder belongs to Windows or your installed programs. Choose another.")
        } else {
            None
        }
    }

    /// What a program needs to read to start: its folder, only its own file
    /// when that folder also holds other things (Downloads, the desktop), or
    /// nothing when every container can read there.
    pub fn program_access<'a>(&self, program: &'a str) -> Option<&'a str> {
        let path = parts(program);
        if self.system.iter().any(|system| inside(&path, system)) {
            return None;
        }
        let cut = program.rfind(['\\', '/'])?;
        let (folder, folder_parts) = (&program[..cut], &path[..path.len() - 1]);
        let home = parts(&self.home);
        let depth = folder_parts
            .starts_with(&home)
            .then(|| folder_parts.len() - home.len());
        let shared = self.too_wide(folder).is_some()
            || match depth {
                Some(0 | 1) => true,
                // OneDrive\Desktop, OneDrive\Documents.
                Some(2) => folder_parts[home.len()].starts_with("onedrive"),
                _ => false,
            };
        Some(if shared { program } else { folder })
    }
}
