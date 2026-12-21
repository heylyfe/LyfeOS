//! The checker: reports anything odd in LyfeOS's folders and registry
//! values without changing anything, and a separate cleanup that deletes
//! only Setup's own leftovers the user saw and confirmed.

use crate::catalogue::{Catalogue, CORE};
use crate::engine::{owned_name, Broken, Setup};
use crate::error::SetupError;
use crate::host::Host;
use crate::plan::{feature_actions, uninstall_entry, Action};
use crate::releases::Releases;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// One thing the checker found.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Finding {
    /// An install or removal did not finish. Setup finishes it on its next
    /// start; [`Setup::clean`] does it now.
    Interrupted(String),
    /// Installed, but files or settings are missing or changed. Fix: repair.
    Broken(Broken),
    /// A file or folder Setup or the Updater made, for something that is
    /// no longer installed. [`Setup::clean`] deletes it.
    LeftoverFile(PathBuf),
    /// A registry value Setup writes, for something no longer installed.
    /// [`Setup::clean`] deletes it.
    LeftoverRegistry { key: String, name: String },
    /// Unfinished Updater download in an installed app. The Updater clears
    /// it on its next run, so the checker only reports it.
    UpdaterTemp(PathBuf),
    /// Data or files people put in a LyfeOS folder. Never deleted by the
    /// checker; uninstall deletes them only when asked to remove the folder.
    UserFiles(PathBuf),
}

impl Finding {
    /// What [`Setup::clean`] can fix.
    pub fn fixable(&self) -> bool {
        matches!(
            self,
            Finding::Interrupted(_) | Finding::LeftoverFile(_) | Finding::LeftoverRegistry { .. }
        )
    }

    /// One plain line for the report.
    pub fn describe(&self) -> String {
        match self {
            Finding::Interrupted(n) => format!("Unfinished install or removal: {n}"),
            Finding::Broken(b) => format!(
                "{} is damaged ({}); repair fixes it",
                b.display,
                b.problems.join("; ")
            ),
            Finding::LeftoverFile(p) => format!("Leftover from an old install: {}", p.display()),
            Finding::LeftoverRegistry { key, name } => {
                let name = if name.is_empty() { "(default)" } else { name };
                format!("Leftover setting: HKCU\\{key} {name}")
            }
            Finding::UpdaterTemp(p) => {
                format!(
                    "Unfinished update download (the Updater clears it): {}",
                    p.display()
                )
            }
            Finding::UserFiles(p) => format!("Your files, kept: {}", p.display()),
        }
    }
}

impl<H: Host, R: Releases> Setup<H, R> {
    /// Report-only scan of LyfeOS's folders, Start menu entries and registry
    /// values. With a catalogue it also finds shortcuts and registry values
    /// of components and features that are no longer installed.
    pub fn check(&self, catalogue: Option<&Catalogue>) -> Result<Vec<Finding>, SetupError> {
        let journals = self.journals()?;
        let mut found = BTreeSet::new();
        let installed: BTreeSet<&str> = journals
            .iter()
            .filter(|(_, j)| j.committed && j.removing.is_none())
            .map(|(n, _)| n.as_str())
            .collect();
        for name in journals.keys().filter(|n| !installed.contains(n.as_str())) {
            found.insert(Finding::Interrupted(name.clone()));
        }
        if found.is_empty() {
            found.extend(self.verify()?.into_iter().map(Finding::Broken));
        }

        let root = &self.paths.root;
        for child in self.host.list_dir(root).unwrap_or_default() {
            let dir = root.join(&child);
            if child == ".setup" {
                if journals.is_empty() {
                    found.insert(Finding::LeftoverFile(dir)); // nothing installed
                }
                continue;
            }
            let Ok(names) = self.host.list_dir(&dir) else {
                found.insert(Finding::UserFiles(dir)); // a file, not an app folder
                continue;
            };
            let live = installed.contains(child.as_str());
            if names.is_empty() && !live {
                found.insert(Finding::LeftoverFile(dir.clone()));
            }
            for name in names {
                let path = dir.join(&name);
                if !owned_name(&name) {
                    // An installed app's own data folder is normal, not worth a line.
                    if !(live && name == "data") {
                        found.insert(Finding::UserFiles(path));
                    }
                } else if !live {
                    found.insert(Finding::LeftoverFile(path));
                } else if (name == "staging"
                    && !self.host.list_dir(&path).unwrap_or_default().is_empty())
                    || name.starts_with(".current-")
                {
                    found.insert(Finding::UpdaterTemp(path));
                }
            }
        }

        if let Some(catalogue) = catalogue {
            // Values an installed unit owns are never leftovers, even if a
            // feature that is off would write the same one.
            let owned: BTreeSet<(String, String)> = journals
                .iter()
                .filter(|(n, _)| installed.contains(n.as_str()))
                .flat_map(|(_, j)| j.actions())
                .filter_map(|a| match a {
                    Action::SetRegistry { key, name, .. } => Some((key, name)),
                    _ => None,
                })
                .collect();
            let mut leftovers = Vec::new();
            for c in &catalogue.components {
                let launcher = self.paths.app_root(&c.id).join("launch.exe");
                if !installed.contains(c.id.as_str()) {
                    let shortcut = self.paths.start_menu.join(format!("{}.lnk", c.name));
                    if c.exe.is_some() && self.host.exists(&shortcut) {
                        found.insert(Finding::LeftoverFile(shortcut));
                    }
                    if c.id == CORE {
                        leftovers.extend(uninstall_entry(&self.paths, "", &launcher));
                    }
                }
                for f in &c.features {
                    if !installed.contains(format!("{}.{}", c.id, f.id).as_str()) {
                        leftovers.extend(feature_actions(c, f, &launcher));
                    }
                }
            }
            for a in leftovers {
                if let Action::SetRegistry { key, name, .. } = a {
                    let present = self.host.reg_get(&key, &name).ok().flatten().is_some();
                    if present && !owned.contains(&(key.clone(), name.clone())) {
                        found.insert(Finding::LeftoverRegistry { key, name });
                    }
                }
            }
        }
        Ok(found.into_iter().collect())
    }

    /// Deletes the fixable findings the user was shown (`seen`) that a fresh
    /// check still finds, and nothing else. Returns what could not be fixed.
    pub fn clean(
        &mut self,
        seen: &[Finding],
        catalogue: Option<&Catalogue>,
    ) -> Result<Vec<String>, SetupError> {
        let mut now = self.check(catalogue)?;
        let mut problems = Vec::new();
        if seen
            .iter()
            .any(|f| matches!(f, Finding::Interrupted(_)) && now.contains(f))
        {
            // Finishing those changes what is left over: look again.
            problems.extend(self.recover().problems);
            now = self.check(catalogue)?;
        }
        let todo: Vec<&Finding> = seen
            .iter()
            .filter(|f| f.fixable() && !matches!(f, Finding::Interrupted(_)) && now.contains(f))
            .collect();
        for f in &todo {
            match f {
                Finding::LeftoverFile(p) => {
                    // `.setup` may name `Programs` folders Setup made.
                    let parents = self.host.read(&p.join("parents")).unwrap_or_default();
                    if let Err(e) = self.host.remove_tree(p) {
                        problems.push(format!("{}: {e}", p.display()));
                    }
                    // Its app folder, our folder and the Start menu folder, once empty.
                    for dir in p.ancestors().skip(1).take(2) {
                        if dir.starts_with(&self.paths.root) || dir == self.paths.start_menu {
                            let _ = self.host.remove_dir_if_empty(dir);
                        }
                    }
                    for dir in String::from_utf8_lossy(&parents).lines().map(PathBuf::from) {
                        if self.paths.root.parent() == Some(dir.as_path())
                            && !self.host.exists(&self.paths.root)
                        {
                            let _ = self.host.remove_dir_if_empty(&dir);
                        }
                    }
                }
                Finding::LeftoverRegistry { key, name } => {
                    let result = self.host.reg_delete_value(key, name).and_then(|()| {
                        // Our own keys (named LyfeOS...) go once empty; shared ones stay.
                        let parts: Vec<&str> = key.split('\\').collect();
                        match parts.iter().position(|p| p.starts_with("LyfeOS")) {
                            Some(i) => (i + 1..=parts.len()).rev().try_for_each(|n| {
                                self.host.reg_delete_key_if_empty(&parts[..n].join("\\"))
                            }),
                            None => Ok(()),
                        }
                    });
                    if let Err(e) = result {
                        problems.push(format!("HKCU\\{key} {name}: {e}"));
                    }
                }
                _ => {}
            }
        }
        let after = self.check(catalogue)?;
        problems.extend(
            todo.iter()
                .filter(|f| after.contains(f))
                .map(|f| format!("still there: {}", f.describe())),
        );
        Ok(problems)
    }
}
