//! "Update everything": one screen listing every installed app with the
//! version a newer LyfeOS pack offers. The Updater does the update itself
//! (signature, hashes, atomic switch, rollback); Setup only lists and asks.

use crate::{Catalogue, Host, Releases, Setup, SetupError};
use std::path::Path;

/// One line of the update screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateRow {
    pub id: String,
    pub name: String,
    /// The active version, as the Updater reads it. `None` if it can't (damaged).
    pub installed: Option<String>,
    /// The version in the pack, if the pack has this app.
    pub available: Option<String>,
    /// The older version kept on this PC, if there is one to go back to.
    pub previous: Option<String>,
}

impl UpdateRow {
    /// A newer, verified release is in the pack.
    pub fn has_update(&self) -> bool {
        match (&self.installed, &self.available) {
            (Some(i), Some(a)) => newer(a, i),
            _ => false,
        }
    }

    pub fn describe(&self) -> String {
        let name = &self.name;
        match (&self.installed, &self.available) {
            (None, _) => format!("{name:<20} damaged: run setup repair"),
            (Some(i), Some(a)) if self.has_update() => format!("{name:<20} {i} -> {a}"),
            (Some(i), _) => format!("{name:<20} {i}, nothing newer here"),
        }
    }
}

/// Semver-ish comparison of dotted numbers; anything unparsable is "not newer".
fn newer(a: &str, b: &str) -> bool {
    let parse = |v: &str| -> Option<Vec<u64>> {
        v.split(['-', '+'])
            .next()?
            .split('.')
            .map(|n| n.parse().ok())
            .collect()
    };
    matches!((parse(a), parse(b)), (Some(a), Some(b)) if a > b)
}

impl<H: Host, R: Releases> Setup<H, R> {
    /// Lists installed apps against `media` (a pack), if there is
    /// one. Writes nothing.
    pub fn updates(
        &self,
        catalogue: &Catalogue,
        media: Option<&Path>,
    ) -> Result<Vec<UpdateRow>, SetupError> {
        let mut rows = Vec::new();
        for (id, journal) in self.committed()? {
            if id.contains('.') {
                continue; // a feature, not an app
            }
            let root = self.paths.app_root(&id);
            let installed = self.releases.inspect(&root, &id).ok();
            let offered = media.filter(|media| {
                catalogue.get(&id).is_some()
                    && self.host.exists(&media.join(&id).join("release.json"))
            });
            let available = match offered {
                Some(media) => Some(self.release(media, &id)?.1.version),
                None => None,
            };
            let previous = self.releases.previous(&root, &id);
            rows.push(UpdateRow {
                id,
                name: journal.display,
                installed,
                available,
                previous,
            });
        }
        Ok(rows)
    }

    /// Updates one installed app from `media` through the Updater.
    pub fn update_app(&mut self, id: &str, media: &Path) -> Result<String, SetupError> {
        let root = self.paths.app_root(id);
        self.check_installed(id)?;
        let switched = self.releases.update(&root, id, &media.join(id));
        self.switched(id, switched)
    }

    /// Goes back to the version an app had before its last update.
    pub fn go_back(&mut self, id: &str) -> Result<String, SetupError> {
        let root = self.paths.app_root(id);
        self.check_installed(id)?;
        let switched = self.releases.go_back(&root, id);
        self.switched(id, switched)
    }

    fn check_installed(&self, id: &str) -> Result<(), SetupError> {
        if !self.committed()?.contains_key(id) || id.contains('.') {
            return Err(SetupError::NotInstalled(id.to_owned()));
        }
        Ok(())
    }

    fn switched(&mut self, id: &str, result: Result<String, String>) -> Result<String, SetupError> {
        let version = result.map_err(|message| SetupError::Release {
            component: id.to_owned(),
            message,
        })?;
        // The new version may have given its program another name.
        self.relink(id)?;
        Ok(version)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn versions_compare_numerically() {
        assert!(super::newer("1.10.0", "1.9.3"));
        assert!(!super::newer("1.0.0", "1.0.0"));
        assert!(!super::newer("bogus", "1.0.0"));
    }
}
