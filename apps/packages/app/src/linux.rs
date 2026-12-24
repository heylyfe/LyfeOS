//! Linux inside Windows (Microsoft's WSL): whether it is on this PC, and
//! whether it came from here. Read from where WSL itself writes it.

/// A Linux of this person. The key is WSL's own name for it, and never the
/// same twice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct System {
    pub key: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Linux {
    systems: Vec<System>,
    /// The one that Packages installed.
    ours: Option<String>,
    /// Windows has what Linux needs, but only after a restart.
    pub restart: bool,
}

impl Linux {
    pub fn new(systems: Vec<System>, ours: Option<String>, restart: bool) -> Self {
        // Container programs bring small ones of their own, for themselves.
        const HIDDEN: [&str; 3] = ["docker-desktop", "rancher-desktop", "podman-"];
        let hidden = |name: &str| HIDDEN.iter().any(|start| name.starts_with(start));
        Self {
            systems: systems.into_iter().filter(|s| !hidden(&s.name)).collect(),
            ours,
            restart,
        }
    }

    pub fn is_here(&self) -> bool {
        !self.systems.is_empty()
    }

    fn ubuntu(&self) -> Option<&System> {
        self.systems.iter().find(|system| system.name == "Ubuntu")
    }

    pub fn is_ours(&self) -> bool {
        self.ubuntu()
            .is_some_and(|ubuntu| self.ours.as_ref() == Some(&ubuntu.key))
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod here {
    use super::{Linux, System};
    use design_tokens::ui::win32::wide;
    use std::path::PathBuf;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::System::Registry as reg;

    const LIST: &str = r"Software\Microsoft\Windows\CurrentVersion\Lxss";

    fn text(key: &str, value: &str) -> Option<String> {
        let (key, value) = (wide(key), wide(value));
        let mut found = [0_u16; 256];
        let mut size = size_of_val(&found) as u32;
        let code = unsafe {
            reg::RegGetValueW(
                reg::HKEY_CURRENT_USER,
                key.as_ptr(),
                value.as_ptr(),
                reg::RRF_RT_REG_SZ,
                null_mut(),
                found.as_mut_ptr().cast(),
                &mut size,
            )
        };
        let length = (size as usize / 2).saturating_sub(1);
        (code == 0).then(|| String::from_utf16_lossy(&found[..length]))
    }

    fn names() -> Vec<String> {
        let (mut names, mut list) = (Vec::new(), null_mut());
        unsafe {
            let (root, path) = (reg::HKEY_CURRENT_USER, wide(LIST));
            if reg::RegOpenKeyExW(root, path.as_ptr(), 0, reg::KEY_READ, &mut list) != 0 {
                return names;
            }
            for index in 0.. {
                // A key's name has at most 255 letters.
                let (mut name, mut length) = ([0_u16; 256], 256);
                let (no, none) = (null(), null_mut());
                let code = reg::RegEnumKeyExW(
                    list,
                    index,
                    name.as_mut_ptr(),
                    &mut length,
                    no,
                    none,
                    null_mut(),
                    null_mut(),
                );
                if code != 0 {
                    break;
                }
                names.push(String::from_utf16_lossy(&name[..length as usize]));
            }
            reg::RegCloseKey(list);
        }
        names
    }

    fn note() -> Option<PathBuf> {
        Some(crate::net::folder()?.join("linux.txt"))
    }

    impl Linux {
        pub fn read() -> Self {
            let systems = names().into_iter().filter_map(|key| {
                let name = text(&format!(r"{LIST}\{key}"), "DistributionName")?;
                Some(System { key, name })
            });
            let ours = note().and_then(|note| std::fs::read_to_string(note).ok());
            // WSL keeps this key only until the next restart.
            let restart = text(&format!(r"{LIST}\InstallStatus"), "");
            let restart = restart.is_some_and(|parts| !parts.is_empty());
            Self::new(systems.collect(), ours, restart)
        }

        /// Remembers that the Ubuntu on this PC came from here.
        pub fn make_ours(&mut self) {
            let key = self.ubuntu().map(|ubuntu| ubuntu.key.clone());
            if let (Some(key), Some(note)) = (key, note()) {
                // Without the note it can only not be removed from here.
                let _ = std::fs::write(note, &key);
                self.ours = Some(key);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn system(key: &str, name: &str) -> System {
        let (key, name) = (key.into(), name.into());
        System { key, name }
    }

    #[test]
    fn dockers_own_linux_does_not_count() {
        let docker = vec![system("{1}", "docker-desktop")];
        assert!(!Linux::new(docker, None, false).is_here());
        assert!(Linux::new(vec![system("{1}", "Debian")], None, false).is_here());
    }

    #[test]
    fn only_the_ubuntu_from_here_can_be_removed() {
        let of = |key: &str, name, ours: Option<&str>| {
            Linux::new(vec![system(key, name)], ours.map(String::from), false).is_ours()
        };
        assert!(of("{1}", "Ubuntu", Some("{1}")));
        assert!(!of("{1}", "Ubuntu", None));
        // Someone removed ours and made another one with the same name.
        assert!(!of("{2}", "Ubuntu", Some("{1}")));
        assert!(!of("{1}", "Debian", Some("{1}")));
    }
}
