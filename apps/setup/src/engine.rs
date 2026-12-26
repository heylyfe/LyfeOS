use crate::catalogue::{Catalogue, Component, CORE};
use crate::error::SetupError;
use crate::host::{Host, RegValue};
use crate::journal::{self, Journal, Record, FORMAT};
use crate::plan::{
    check_action, feature_actions, uninstall_entry, Action, Op, Paths, Plan, Source, Unit,
};
use crate::releases::{ReleaseFileInfo, ReleaseInfo, Releases};
use design_tokens::ui::IconKind;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use updater_core::MAX_MANIFEST_BYTES;

/// The launcher binary inside the signed `setup` release (apps/setup/launcher).
pub const LAUNCHER: &str = "bin/launch.exe";
/// The app logo beside the launcher, used by its Start menu shortcut.
pub const LOGO_FILE: &str = "logo.ico";

/// Programs that were named like a program of Windows, and their names now, as
/// `(before, now)` payload paths. Installs made before still say the old name
/// in `launch.json`, and going back to an older version needs it again.
pub const RENAMED: [(&str, &str); 4] = [
    ("calculator/calculator.exe", "calculator/calculator-app.exe"),
    ("explorer/explorer.exe", "explorer/explorer-app.exe"),
    ("notepad/notepad.exe", "notepad/notepad-app.exe"),
    ("widgets/widgets.exe", "widgets/widgets-app.exe"),
];

/// One journalled unit on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub name: String,
    pub version: String,
    /// False if an install or removal was interrupted; run `recover`.
    pub complete: bool,
}

/// What really happened, judged by re-reading the disk and registry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub done: Vec<String>,
    pub rolled_back: Vec<String>,
    /// Anything that differs from the plan. Empty means verified.
    pub problems: Vec<String>,
    /// `recover` only: components whose install was interrupted and rolled
    /// back. Offer "Finish installing" with `plan_install` for these.
    pub interrupted: Vec<String>,
    /// The user cancelled; the install was rolled back.
    pub cancelled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Installing,
    Removing,
    /// Undoing a failed install.
    RollingBack,
}

/// Sent after every step, for a progress bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub phase: Phase,
    /// Display name of the component or feature being worked on.
    pub unit: String,
    pub done: usize,
    pub total: usize,
}

/// An installed component or feature that no longer matches what was installed.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Broken {
    pub name: String,
    pub display: String,
    pub problems: Vec<String>,
}

impl Report {
    pub fn ok(&self) -> bool {
        self.problems.is_empty() && self.rolled_back.is_empty() && !self.cancelled
    }
}

pub struct Setup<H: Host, R: Releases> {
    pub host: H,
    pub releases: R,
    pub paths: Paths,
}

fn sha_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn join_rel(base: &Path, rel: &str) -> PathBuf {
    rel.split('/')
        .fold(base.to_path_buf(), |p, part| p.join(part))
}

fn io_err(what: &Path, e: std::io::Error) -> SetupError {
    SetupError::Io(format!("{}: {e}", what.display()))
}

impl<H: Host, R: Releases> Setup<H, R> {
    pub fn new(host: H, releases: R, paths: Paths) -> Self {
        Self {
            host,
            releases,
            paths,
        }
    }

    fn parents_file(&self) -> PathBuf {
        self.paths.root.join(".setup").join("parents")
    }

    fn journal_path(&self, name: &str) -> PathBuf {
        self.paths.journals().join(format!("{name}.jsonl"))
    }

    pub(crate) fn journals(&self) -> Result<BTreeMap<String, Journal>, SetupError> {
        let dir = self.paths.journals();
        let mut out = BTreeMap::new();
        if !self.host.exists(&dir) {
            return Ok(out);
        }
        for file in self.host.list_dir(&dir).map_err(|e| io_err(&dir, e))? {
            if let Some(name) = file.strip_suffix(".jsonl") {
                out.insert(
                    name.to_owned(),
                    journal::read(&self.host, &dir.join(&file))?,
                );
            }
        }
        Ok(out)
    }

    /// Components (`explorer`) and enabled features (`explorer.open-with`).
    pub fn installed(&self) -> Result<Vec<Installed>, SetupError> {
        Ok(self
            .journals()?
            .into_iter()
            .map(|(name, j)| Installed {
                name,
                version: j.version,
                complete: j.committed && j.removing.is_none(),
            })
            .collect())
    }

    /// The `launch.json` a renamed app must have now, for the release that is
    /// active. `None` for every other unit.
    fn launch_config(&self, name: &str, journal: &Journal) -> Option<(PathBuf, String)> {
        let app = self.paths.app_root(name);
        let path = app.join("launch.json");
        let installed = journal.actions().into_iter().find_map(|a| match a {
            Action::WriteFile {
                path: written,
                source: Source::Text(text),
                ..
            } if written == path => Some(text),
            _ => None,
        })?;
        let value: serde_json::Value = serde_json::from_str(&installed).ok()?;
        let exe = value["exe"].as_str()?;
        let other = RENAMED.iter().find_map(|&(before, now)| match exe {
            e if e == before => Some(now),
            e if e == now => Some(before),
            _ => None,
        })?;
        // A release that can't be read is for the Updater's check to report.
        let in_release = |wanted: &str| {
            let pointer = self.host.read(&app.join("current.json")).ok()?;
            let release = release_of(&pointer)?;
            let file = app.join("releases").join(release).join("release.json");
            let (_, info) = self.release_at(&file, name).ok()?;
            Some(info.files.iter().any(|f| f.path == wanted))
        };
        let config = if in_release(exe) == Some(false) && in_release(other) == Some(true) {
            serde_json::json!({ "exe": other }).to_string()
        } else {
            installed
        };
        Some((path, config))
    }

    /// Makes `launch.json` name the program of the active release, after an
    /// update or going back renamed it. Shortcuts and startup entries point at
    /// `launch.exe`, so they keep working. `true` when it was written.
    pub fn relink(&mut self, name: &str) -> Result<bool, SetupError> {
        let journals = self.journals()?;
        let Some(journal) = journals
            .get(name)
            .filter(|j| j.committed && j.removing.is_none())
        else {
            return Ok(false);
        };
        let Some((path, config)) = self.launch_config(name, journal) else {
            return Ok(false);
        };
        match self.host.read(&path) {
            Ok(bytes) if bytes == config.as_bytes() => return Ok(false),
            Ok(_) => self.host.remove_file(&path).map_err(|e| io_err(&path, e))?,
            Err(_) => {}
        }
        self.host
            .write_new(&path, config.as_bytes())
            .map_err(|e| io_err(&path, e))?;
        Ok(true)
    }

    /// [`Setup::relink`] for every installed app, for those an older Updates
    /// window switched. Returns the ones it changed.
    pub fn relink_all(&mut self) -> Result<Vec<String>, SetupError> {
        let mut changed = Vec::new();
        for name in self.journals()?.into_keys() {
            if !name.contains('.') && self.relink(&name)? {
                changed.push(name);
            }
        }
        Ok(changed)
    }

    pub(crate) fn committed(&self) -> Result<BTreeMap<String, Journal>, SetupError> {
        let journals = self.journals()?;
        let pending: Vec<String> = journals
            .iter()
            .filter(|(_, j)| !j.committed || j.removing.is_some())
            .map(|(n, _)| n.clone())
            .collect();
        if !pending.is_empty() {
            return Err(SetupError::NeedsRecovery(pending));
        }
        Ok(journals)
    }

    pub(crate) fn release(
        &self,
        bundle: &Path,
        id: &str,
    ) -> Result<(Vec<u8>, ReleaseInfo), SetupError> {
        self.release_at(&bundle.join(id).join("release.json"), id)
    }

    fn release_at(&self, path: &Path, id: &str) -> Result<(Vec<u8>, ReleaseInfo), SetupError> {
        let err = |message: String| SetupError::Release {
            component: id.to_owned(),
            message,
        };
        let path = path.to_path_buf();
        let bytes = self
            .host
            .read(&path)
            .map_err(|e| err(format!("{}: {e}", path.display())))?;
        if bytes.len() as u64 > MAX_MANIFEST_BYTES {
            return Err(err("release.json is too large".to_owned()));
        }
        let info = self.releases.verify(&bytes, id).map_err(err)?;
        Ok((bytes, info))
    }

    /// Reads `catalogue.json` from the signed `setup` release in `bundle`.
    pub fn load_catalogue(&self, bundle: &Path) -> Result<Catalogue, SetupError> {
        let dir = bundle.join(CORE);
        self.catalogue_at(&dir.join("release.json"), &dir.join("payload"))
    }

    /// Reads the catalogue of the installed Setup (no install media needed),
    /// for uninstalling from Apps & Features.
    pub fn load_installed_catalogue(&self) -> Result<Catalogue, SetupError> {
        let app = self.paths.app_root(CORE);
        let pointer = self
            .host
            .read(&app.join("current.json"))
            .map_err(|e| io_err(&app.join("current.json"), e))?;
        let release =
            release_of(&pointer).ok_or_else(|| SetupError::NotInstalled(CORE.to_owned()))?;
        let dir = app.join("releases").join(release);
        self.catalogue_at(&dir.join("release.json"), &dir.join("payload"))
    }

    fn catalogue_at(&self, release: &Path, payload: &Path) -> Result<Catalogue, SetupError> {
        let (_, info) = self.release_at(release, CORE)?;
        let err = |message: &str| SetupError::Release {
            component: CORE.to_owned(),
            message: message.to_owned(),
        };
        let file = info
            .files
            .iter()
            .find(|f| f.path == "catalogue.json")
            .ok_or_else(|| err("the signed release has no catalogue.json"))?;
        let path = payload.join("catalogue.json");
        let bytes = self.host.read(&path).map_err(|e| io_err(&path, e))?;
        if bytes.len() as u64 != file.size || sha_hex(&bytes) != file.sha256 {
            return Err(err("catalogue.json does not match the signed release"));
        }
        Catalogue::from_json(&bytes)
    }

    /// Names inside an app folder that Setup or the Updater own. Anything
    /// else there (`data`, files people added) is kept unless they ask for
    /// the whole folder to go.
    fn refuse_foreign(&self, app: &Path) -> Result<(), SetupError> {
        if !self.host.exists(app) {
            return Ok(());
        }
        let owned: Vec<String> = self
            .host
            .list_dir(app)
            .map_err(|e| io_err(app, e))?
            .into_iter()
            .filter(|n| owned_name(n))
            .collect();
        if owned.is_empty() {
            Ok(())
        } else {
            Err(SetupError::Unsafe(format!(
                "{} still holds files from an earlier install ({}); run the checker to tidy them up",
                app.display(),
                owned.join(", ")
            )))
        }
    }

    fn check_space(&self, bytes: u64) -> Result<(), SetupError> {
        match self.host.free_space(&self.paths.root) {
            Some(available) if available < bytes => Err(SetupError::NotEnoughSpace {
                needed: bytes,
                available,
            }),
            _ => Ok(()),
        }
    }

    /// Dry run: install `selection` plus its dependencies. Already-installed
    /// components are skipped. Nothing is written.
    pub fn plan_install(
        &self,
        catalogue: &Catalogue,
        bundle: &Path,
        selection: &[&str],
    ) -> Result<Plan, SetupError> {
        let installed = self.committed()?;
        let mut units = Vec::new();
        let mut bytes = 0;
        let mut launcher = None;
        for c in catalogue.resolve(selection)? {
            if installed.contains_key(&c.id) {
                continue;
            }
            self.refuse_foreign(&self.paths.app_root(&c.id))?;
            let unit = self.component_unit(c, bundle, &mut launcher)?;
            bytes += unit
                .actions
                .iter()
                .map(|a| match a {
                    Action::WriteFile { size, .. } => *size,
                    _ => 0,
                })
                .sum::<u64>();
            units.push(unit);
        }
        self.check_space(bytes)?;
        Ok(Plan {
            units,
            remove_data: false,
            bytes,
        })
    }

    /// The install unit of one component, from its signed release in `bundle`.
    fn component_unit(
        &self,
        c: &Component,
        bundle: &Path,
        launcher: &mut Option<ReleaseFileInfo>,
    ) -> Result<Unit, SetupError> {
        if c.exe.is_some() && launcher.is_none() {
            let (_, setup) = self.release(bundle, CORE)?;
            let file = setup.files.into_iter().find(|f| f.path == LAUNCHER);
            *launcher = Some(file.ok_or_else(|| SetupError::Release {
                component: CORE.to_owned(),
                message: format!("the signed release has no {LAUNCHER}"),
            })?);
        }
        let (envelope, info) = self.release(bundle, &c.id)?;
        let app = self.paths.app_root(&c.id);
        let release_dir = app.join("releases").join(&info.release_id);
        let payload = release_dir.join("payload");
        let bundle_payload = bundle.join(&c.id).join("payload");
        let mut actions = vec![
            Action::CreateDir {
                path: self.paths.root.clone(),
            },
            Action::AppRoot { path: app.clone() },
            Action::WriteFile {
                path: release_dir.join("release.json"),
                source: Source::Bundle(bundle.join(&c.id).join("release.json")),
                size: envelope.len() as u64,
                sha256: sha_hex(&envelope),
            },
        ];
        for f in &info.files {
            actions.push(Action::WriteFile {
                path: join_rel(&payload, &f.path),
                source: Source::Bundle(join_rel(&bundle_payload, &f.path)),
                size: f.size,
                sha256: f.sha256.clone(),
            });
        }
        // The Updater's documented activation pointer (docs/updates/DESIGN.md).
        let pointer = format!(
            "{{\"format\":\"app-current-v1\",\"release\":\"{}\"}}",
            info.release_id
        );
        actions.push(Action::WriteFile {
            path: app.join("current.json"),
            size: pointer.len() as u64,
            sha256: sha_hex(pointer.as_bytes()),
            source: Source::Text(pointer),
        });
        let entry = match &c.exe {
            Some(exe) if info.files.iter().any(|f| &f.path == exe) => {
                // Stable entry point: shortcuts and verbs keep working after updates.
                let file = launcher.as_ref().expect("loaded above");
                let config = serde_json::json!({ "exe": exe }).to_string();
                actions.push(Action::WriteFile {
                    path: app.join("launch.exe"),
                    source: Source::Bundle(join_rel(&bundle.join(CORE).join("payload"), LAUNCHER)),
                    size: file.size,
                    sha256: file.sha256.clone(),
                });
                actions.push(Action::WriteFile {
                    path: app.join("launch.json"),
                    size: config.len() as u64,
                    sha256: sha_hex(config.as_bytes()),
                    source: Source::Text(config),
                });
                let logo = IconKind::for_app(&c.id).ico();
                actions.push(Action::WriteFile {
                    path: app.join(LOGO_FILE),
                    source: Source::Logo(c.id.clone()),
                    size: logo.len() as u64,
                    sha256: sha_hex(&logo),
                });
                Some(app.join("launch.exe"))
            }
            Some(exe) => {
                return Err(SetupError::Release {
                    component: c.id.clone(),
                    message: format!("{exe} is not in the signed release"),
                })
            }
            None => None,
        };
        if let Some(entry) = &entry {
            actions.push(Action::CreateDir {
                path: self.paths.start_menu.clone(),
            });
            actions.push(Action::Shortcut {
                path: self.paths.start_menu.join(format!("{}.lnk", c.name)),
                target: entry.clone(),
            });
            if c.id == CORE {
                actions.extend(uninstall_entry(&self.paths, &info.version, entry));
            }
        }
        // Catch missing media files now, before anything is written.
        for a in &actions {
            if let Action::WriteFile {
                source: Source::Bundle(src),
                ..
            } = a
            {
                if !self.host.exists(src) {
                    return Err(SetupError::Release {
                        component: c.id.clone(),
                        message: format!("{} is missing from the install media", src.display()),
                    });
                }
            }
        }
        let mut requires = c.depends.clone();
        if c.id != CORE {
            requires.push(CORE.to_owned());
        }
        Ok(Unit {
            name: c.id.clone(),
            display: c.name.clone(),
            op: Op::Install,
            version: info.version,
            actions,
            entry,
            requires,
        })
    }

    /// Dry run: turn shell-integration features of an installed component on
    /// or off, each on its own.
    pub fn plan_features(
        &self,
        catalogue: &Catalogue,
        component: &str,
        enable: &[&str],
        disable: &[&str],
    ) -> Result<Plan, SetupError> {
        let installed = self.committed()?;
        let journal = installed
            .get(component)
            .ok_or_else(|| SetupError::NotInstalled(component.to_owned()))?;
        let mut units = Vec::new();
        for f in disable {
            let name = format!("{component}.{f}");
            let j = installed
                .get(&name)
                .ok_or_else(|| SetupError::NotInstalled(name.clone()))?;
            units.push(remove_unit(name, j));
        }
        for f in enable {
            let c = catalogue
                .get(component)
                .ok_or_else(|| SetupError::UnknownComponent(component.to_owned()))?;
            let feature = c.features.iter().find(|x| x.id == *f).ok_or_else(|| {
                SetupError::UnknownFeature {
                    component: component.to_owned(),
                    feature: (*f).to_owned(),
                }
            })?;
            let name = format!("{component}.{f}");
            if installed.contains_key(&name) {
                continue;
            }
            let entry = journal
                .entry
                .as_ref()
                .ok_or_else(|| SetupError::Catalogue(format!("{component} has no exe")))?;
            units.push(Unit {
                name,
                display: feature.label.clone(),
                op: Op::Install,
                version: journal.version.clone(),
                actions: feature_actions(c, feature, entry),
                entry: None,
                requires: vec![component.to_owned()],
            });
        }
        Ok(Plan {
            units,
            remove_data: false,
            bytes: 0,
        })
    }

    /// Dry run: remove components (and their features). Refused while another
    /// installed component still needs one of them. User data stays unless
    /// `remove_data`.
    pub fn plan_uninstall(
        &self,
        catalogue: &Catalogue,
        ids: &[&str],
        remove_data: bool,
    ) -> Result<Plan, SetupError> {
        let installed = self.committed()?;
        let components: BTreeSet<String> = installed
            .keys()
            .filter(|n| !n.contains('.'))
            .cloned()
            .collect();
        for id in ids {
            if !components.contains(*id) {
                return Err(SetupError::NotInstalled((*id).to_owned()));
            }
            let needed_by: Vec<String> = catalogue
                .dependents(id, &components)
                .into_iter()
                .filter(|d| !ids.contains(&d.as_str()))
                .collect();
            if !needed_by.is_empty() {
                return Err(SetupError::DependencyInUse {
                    component: (*id).to_owned(),
                    needed_by,
                });
            }
        }
        // Dependents before their dependencies; Setup itself last. Components a
        // newer catalogue no longer lists go first, so they can still be removed.
        let (known, dropped): (Vec<&str>, Vec<&str>) =
            ids.iter().partition(|id| catalogue.get(id).is_some());
        let ordered = catalogue
            .resolve(&known)?
            .into_iter()
            .rev()
            .map(|c| c.id.as_str())
            .filter(|id| ids.contains(id));
        let mut units = Vec::new();
        for id in dropped.into_iter().chain(ordered) {
            let prefix = format!("{id}.");
            for (name, j) in installed.iter().filter(|(n, _)| n.starts_with(&prefix)) {
                units.push(remove_unit(name.clone(), j));
            }
            units.push(remove_unit(id.to_owned(), &installed[id]));
        }
        Ok(Plan {
            units,
            remove_data,
            bytes: 0,
        })
    }

    /// Applies a plan the user confirmed. `confirmation` must be
    /// `plan.hash()` of this exact plan. An install that fails anywhere is
    /// rolled back completely, together with every unit this plan installed.
    pub fn apply(&mut self, plan: &Plan, confirmation: &str) -> Result<Report, SetupError> {
        self.apply_with(plan, confirmation, &mut |_| true)
    }

    /// [`Setup::apply`] with a progress callback after every step. Returning
    /// `false` while installing cancels: everything this plan wrote is
    /// rolled back, as for a failure. Removals always finish.
    pub fn apply_with(
        &mut self,
        plan: &Plan,
        confirmation: &str,
        progress: &mut dyn FnMut(&Progress) -> bool,
    ) -> Result<Report, SetupError> {
        let hash = plan.hash();
        if confirmation != hash {
            return Err(SetupError::PlanNotConfirmed);
        }
        let journals = self.journals()?;
        for (i, unit) in plan.units.iter().enumerate() {
            for action in &unit.actions {
                check_action(&self.paths, action)?;
            }
            let earlier = &plan.units[..i];
            let stale = match unit.op {
                // A repair removes a unit and installs it again in one plan.
                Op::Install => {
                    journals.contains_key(&unit.name)
                        && !earlier
                            .iter()
                            .any(|u| u.op == Op::Remove && u.name == unit.name)
                }
                Op::Remove => journals.get(&unit.name).is_none_or(|j| {
                    !j.committed || j.removing.is_some() || j.actions() != unit.actions
                }),
            };
            if stale {
                return Err(SetupError::StalePlan(format!("{} changed", unit.name)));
            }
            for required in unit.requires.iter().filter(|_| unit.op == Op::Install) {
                let present = journals
                    .get(required)
                    .is_some_and(|j| j.committed && j.removing.is_none())
                    && !earlier
                        .iter()
                        .any(|u| u.op == Op::Remove && &u.name == required);
                let installed_earlier = earlier
                    .iter()
                    .any(|u| u.op == Op::Install && &u.name == required);
                if !present && !installed_earlier {
                    return Err(SetupError::StalePlan(format!(
                        "{} needs {required}, which is not installed",
                        unit.name
                    )));
                }
            }
        }
        self.check_space(plan.bytes)?;

        let total: usize = plan.units.iter().map(|u| u.actions.len()).sum();
        let mut done = 0;
        let mut report = Report::default();
        let mut installed_now: Vec<String> = Vec::new();
        for unit in &plan.units {
            let phase = match unit.op {
                Op::Install => Phase::Installing,
                Op::Remove => Phase::Removing,
            };
            let mut step = || {
                done += 1;
                progress(&Progress {
                    phase,
                    unit: unit.display.clone(),
                    done,
                    total,
                })
            };
            match unit.op {
                Op::Install => match self.install_unit(unit, &hash, &mut step) {
                    Ok(()) => {
                        installed_now.push(unit.name.clone());
                        report.done.push(unit.name.clone());
                    }
                    Err(problems) => {
                        if problems.is_empty() {
                            report.cancelled = true;
                        }
                        report.problems.extend(problems);
                        report.done.retain(|n| !installed_now.contains(n));
                        let undo = std::iter::once(unit.clone()).chain(
                            installed_now
                                .iter()
                                .rev()
                                .filter_map(|n| plan.units.iter().find(|u| &u.name == n).cloned()),
                        );
                        for u in undo {
                            let (mut undone, steps) = (0, u.actions.len());
                            let p = self.undo_unit(&u.name, false, &mut || {
                                undone += 1;
                                progress(&Progress {
                                    phase: Phase::RollingBack,
                                    unit: u.display.clone(),
                                    done: undone.min(steps),
                                    total: steps,
                                });
                            });
                            if p.is_empty() {
                                report.rolled_back.push(u.name);
                            } else {
                                report.problems.extend(p);
                            }
                        }
                        return Ok(report);
                    }
                },
                Op::Remove => {
                    let p = self.undo_unit(&unit.name, plan.remove_data, &mut || {
                        step();
                    });
                    if !p.is_empty() {
                        // The journal stays; running the removal again or `recover` resumes it.
                        report.problems.extend(p);
                        return Ok(report);
                    }
                    report.done.push(unit.name.clone());
                }
            }
        }
        Ok(report)
    }

    /// What an uninstall plan leaves in place: `data` and anything people
    /// put in the app folders. With `remove_data` these are deleted too, so
    /// show this list before asking.
    pub fn kept_files(&self, plan: &Plan) -> Vec<PathBuf> {
        let mut kept = Vec::new();
        for unit in plan.units.iter().filter(|u| u.op == Op::Remove) {
            for action in &unit.actions {
                if let Action::AppRoot { path } = action {
                    let children = self.host.list_dir(path).unwrap_or_default();
                    kept.extend(
                        children
                            .into_iter()
                            .filter(|c| !owned_name(c))
                            .map(|c| path.join(c)),
                    );
                }
            }
        }
        kept
    }

    /// Re-checks every installed component and feature against what was
    /// installed. The active release is checked by the Updater, so updates
    /// it made are not reported as damage.
    pub fn verify(&self) -> Result<Vec<Broken>, SetupError> {
        let mut broken = Vec::new();
        for (name, j) in self.committed()? {
            let app = self.paths.app_root(&name);
            let feature = name.contains('.');
            // A renamed program: what it must say depends on the active release.
            let renamed = self.launch_config(&name, &j);
            let mut problems: Vec<String> = j
                .intents
                .iter()
                .filter_map(|r| match r {
                    Record::Intent { action, .. } => Some(action),
                    _ => None,
                })
                .filter(|a| {
                    if let (Some((config, _)), Action::WriteFile { path, .. }) = (&renamed, a) {
                        if path == config {
                            return false;
                        }
                    }
                    // Release files and the pointer belong to the Updater after install.
                    feature
                        || !matches!(a, Action::WriteFile { path, .. }
                            if path.starts_with(app.join("releases")) || *path == app.join("current.json"))
                })
                .filter_map(|a| self.present_problem(a))
                .collect();
            if let Some((path, config)) = &renamed {
                if self.host.read(path).ok().as_deref() != Some(config.as_bytes()) {
                    problems.push(format!("{} names another program", path.display()));
                }
            }
            if !feature {
                if let Err(e) = self.releases.inspect(&app, &name) {
                    problems.push(format!("Updater check failed: {e}"));
                }
            }
            if !problems.is_empty() {
                broken.push(Broken {
                    name,
                    display: j.display,
                    problems,
                });
            }
        }
        Ok(broken)
    }

    /// Dry run: reinstall components from the install media, keeping user
    /// data, and turn their features back on. With no ids, repairs whatever
    /// [`Setup::verify`] reports.
    pub fn plan_repair(
        &self,
        catalogue: &Catalogue,
        bundle: &Path,
        ids: &[&str],
    ) -> Result<Plan, SetupError> {
        let installed = self.committed()?;
        let mut targets: Vec<String> = ids.iter().map(|s| (*s).to_owned()).collect();
        if targets.is_empty() {
            for b in self.verify()? {
                let id = b.name.split('.').next().unwrap_or_default().to_owned();
                if !targets.contains(&id) {
                    targets.push(id);
                }
            }
        }
        let mut units = Vec::new();
        let mut bytes = 0;
        let mut launcher = None;
        for id in &targets {
            let journal = installed
                .get(id)
                .ok_or_else(|| SetupError::NotInstalled(id.clone()))?;
            let c = catalogue
                .get(id)
                .ok_or_else(|| SetupError::UnknownComponent(id.clone()))?;
            let install = self.component_unit(c, bundle, &mut launcher)?;
            if version_lt(&install.version, &journal.version) {
                return Err(SetupError::Release {
                    component: id.clone(),
                    message: format!(
                        "the install media has {}, older than the installed {}",
                        install.version, journal.version
                    ),
                });
            }
            let prefix = format!("{id}.");
            let features: Vec<(&String, &Journal)> = installed
                .iter()
                .filter(|(n, _)| n.starts_with(&prefix))
                .collect();
            for (name, j) in &features {
                units.push(remove_unit((*name).clone(), j));
            }
            units.push(remove_unit(id.clone(), journal));
            bytes += install
                .actions
                .iter()
                .map(|a| match a {
                    Action::WriteFile { size, .. } => *size,
                    _ => 0,
                })
                .sum::<u64>();
            let entry = install.entry.clone();
            units.push(install);
            for (name, _) in features {
                let fid = &name[prefix.len()..];
                if let (Some(f), Some(entry)) = (c.features.iter().find(|f| f.id == fid), &entry) {
                    units.push(Unit {
                        name: name.clone(),
                        display: f.label.clone(),
                        op: Op::Install,
                        version: journal.version.clone(),
                        actions: feature_actions(c, f, entry),
                        entry: None,
                        requires: vec![id.clone()],
                    });
                }
            }
        }
        self.check_space(bytes)?;
        Ok(Plan {
            units,
            remove_data: false,
            bytes,
        })
    }

    /// After a crash or power loss: rolls back interrupted installs and
    /// finishes interrupted removals, from their journals.
    pub fn recover(&mut self) -> Report {
        let mut report = Report::default();
        let dir = self.paths.journals();
        let names = match self.host.list_dir(&dir) {
            Ok(files) => files,
            Err(_) => return report,
        };
        let mut journals = Vec::new();
        for file in names {
            let Some(name) = file.strip_suffix(".jsonl") else {
                continue;
            };
            match journal::read(&self.host, &dir.join(&file)) {
                Ok(j) => journals.push((name.to_owned(), j)),
                Err(e) => report.problems.push(e.to_string()),
            }
        }
        // An interrupted install rolls back its whole plan, like a failed apply.
        let failed_plans: BTreeSet<String> = journals
            .iter()
            .filter(|(_, j)| !j.committed && j.removing.is_none())
            .map(|(_, j)| j.plan.clone())
            .collect();
        let mut pending: Vec<(String, Option<bool>)> = journals
            .into_iter()
            .filter(|(_, j)| !j.committed || j.removing.is_some() || failed_plans.contains(&j.plan))
            .map(|(name, j)| (name, j.removing))
            .collect();
        // Features before components, dependents before Setup itself.
        pending.sort_by_key(|(name, _)| (!name.contains('.'), name == CORE));
        for (name, removing) in pending {
            let interrupted_removal = removing.is_some();
            let remove_data = removing.unwrap_or(false);
            let p = self.undo_unit(&name, remove_data, &mut || {});
            if p.is_empty() {
                if !interrupted_removal && !name.contains('.') {
                    report.interrupted.push(name.clone());
                }
                report.done.push(name);
            } else {
                report.problems.extend(p);
            }
        }
        report
    }

    fn install_unit(
        &mut self,
        unit: &Unit,
        hash: &str,
        on_step: &mut dyn FnMut() -> bool,
    ) -> Result<(), Vec<String>> {
        let jp = self.journal_path(&unit.name);
        let fail = |e: SetupError| vec![format!("{}: {e}", unit.name)];
        let begin = Record::Begin {
            format: FORMAT.to_owned(),
            name: unit.name.clone(),
            version: unit.version.clone(),
            plan: hash.to_owned(),
            entry: unit.entry.clone(),
            display: unit.display.clone(),
        };
        // The journal's own folder may create our root and the `Programs`
        // folder above it: record those too, so undo can remove them.
        let made: Vec<PathBuf> = self
            .paths
            .root
            .ancestors()
            .take_while(|p| !self.host.exists(p))
            .map(Path::to_path_buf)
            .collect();
        journal::append(&mut self.host, &jp, &begin).map_err(fail)?;
        for dir in made.into_iter().rev() {
            let action = Action::CreateDir { path: dir };
            if check_action(&self.paths, &action).is_ok() {
                let made = Record::Intent {
                    action,
                    previous: None,
                    created_keys: vec![],
                };
                journal::append(&mut self.host, &jp, &made).map_err(fail)?;
            }
        }
        for action in &unit.actions {
            self.do_action(&jp, action).map_err(fail)?;
            if !on_step() {
                return Err(Vec::new()); // cancelled
            }
        }
        // Verify by re-reading, never from return codes.
        let journal = journal::read(&self.host, &jp).map_err(fail)?;
        let mut problems: Vec<String> = journal
            .intents
            .iter()
            .filter_map(|r| match r {
                Record::Intent { action, .. } => self.present_problem(action),
                _ => None,
            })
            .map(|p| format!("{}: {p}", unit.name))
            .collect();
        if !unit.name.contains('.') {
            match self
                .releases
                .inspect(&self.paths.app_root(&unit.name), &unit.name)
            {
                Ok(v) if v == unit.version => {}
                Ok(v) => problems.push(format!(
                    "{}: Updater reports {v}, expected {}",
                    unit.name, unit.version
                )),
                Err(e) => problems.push(format!("{}: Updater check failed: {e}", unit.name)),
            }
        }
        if problems.is_empty() {
            journal::append(&mut self.host, &jp, &Record::Commit).map_err(fail)?;
            Ok(())
        } else {
            Err(problems)
        }
    }

    fn do_action(&mut self, jp: &Path, action: &Action) -> Result<(), SetupError> {
        let intent = |previous: Option<RegValue>, created_keys: Vec<String>| Record::Intent {
            action: action.clone(),
            previous,
            created_keys,
        };
        match action {
            Action::CreateDir { path } => {
                // Journal every folder this creates, outermost first, so undo
                // removes the parents it made too (e.g. a missing `Programs`).
                let missing: Vec<&Path> = path
                    .ancestors()
                    .take_while(|p| {
                        !self.host.exists(p)
                            && check_action(
                                &self.paths,
                                &Action::CreateDir {
                                    path: p.to_path_buf(),
                                },
                            )
                            .is_ok()
                    })
                    .collect();
                for dir in missing.into_iter().rev() {
                    let created = Record::Intent {
                        action: Action::CreateDir {
                            path: dir.to_path_buf(),
                        },
                        previous: None,
                        created_keys: vec![],
                    };
                    journal::append(&mut self.host, jp, &created)?;
                    self.host.create_dir_all(dir).map_err(|e| io_err(dir, e))?;
                }
                Ok(())
            }
            Action::AppRoot { path } => {
                self.refuse_foreign(path)?;
                journal::append(&mut self.host, jp, &intent(None, vec![]))?;
                self.host.create_dir_all(path).map_err(|e| io_err(path, e))
            }
            Action::WriteFile {
                path,
                source,
                size,
                sha256,
            } => {
                let bytes = match source {
                    Source::Bundle(src) => self.host.read(src).map_err(|e| io_err(src, e))?,
                    Source::Text(text) => text.as_bytes().to_vec(),
                    Source::Logo(id) => IconKind::for_app(id).ico(),
                };
                if bytes.len() as u64 != *size || sha_hex(&bytes) != *sha256 {
                    return Err(SetupError::StalePlan(format!(
                        "{} does not match the plan",
                        path.display()
                    )));
                }
                if self.host.exists(path) {
                    if self.host.read(path).is_ok_and(|b| sha_hex(&b) == *sha256) {
                        return Ok(());
                    }
                    return Err(SetupError::StalePlan(format!(
                        "{} already exists",
                        path.display()
                    )));
                }
                journal::append(&mut self.host, jp, &intent(None, vec![]))?;
                self.host
                    .write_new(path, &bytes)
                    .map_err(|e| io_err(path, e))
            }
            Action::SetRegistry { key, name, value } => {
                let reg = |e: std::io::Error| SetupError::Io(format!("HKCU\\{key} {name}: {e}"));
                let previous = self.host.reg_get(key, name).map_err(reg)?;
                if previous.as_ref() == Some(value) {
                    return Ok(());
                }
                let parts: Vec<&str> = key.split('\\').collect();
                let mut created = Vec::new();
                for n in (2..=parts.len()).rev() {
                    let k = parts[..n].join("\\");
                    if self.host.reg_key_exists(&k).map_err(reg)? {
                        break;
                    }
                    created.push(k);
                }
                journal::append(&mut self.host, jp, &intent(previous, created))?;
                self.host.reg_set(key, name, value).map_err(reg)
            }
            Action::Shortcut { path, target } => {
                if self.host.exists(path) {
                    return Err(SetupError::StalePlan(format!(
                        "{} already exists",
                        path.display()
                    )));
                }
                journal::append(&mut self.host, jp, &intent(None, vec![]))?;
                self.host
                    .create_shortcut(path, target)
                    .map_err(|e| io_err(path, e))
            }
        }
    }

    fn present_problem(&self, action: &Action) -> Option<String> {
        let ok = match action {
            Action::CreateDir { path }
            | Action::AppRoot { path }
            | Action::Shortcut { path, .. } => self.host.exists(path),
            Action::WriteFile { path, sha256, .. } => {
                self.host.read(path).is_ok_and(|b| sha_hex(&b) == *sha256)
            }
            Action::SetRegistry { key, name, value } => {
                self.host.reg_get(key, name).ok().flatten().as_ref() == Some(value)
            }
        };
        (!ok).then(|| format!("not as planned after install: {action:?}"))
    }

    /// Undoes a unit's journal in reverse and verifies. Safe to repeat. The
    /// journal is deleted only once everything verified.
    fn undo_unit(
        &mut self,
        name: &str,
        remove_data: bool,
        on_step: &mut dyn FnMut(),
    ) -> Vec<String> {
        let jp = self.journal_path(name);
        if !self.host.exists(&jp) {
            return Vec::new();
        }
        let journal = match journal::read(&self.host, &jp) {
            Ok(j) => j,
            Err(e) => return vec![e.to_string()],
        };
        let sealed = if journal.torn {
            journal::seal_torn(&mut self.host, &jp)
        } else {
            Ok(())
        };
        if let Err(e) = sealed
            .and_then(|()| journal::append(&mut self.host, &jp, &Record::Removing { remove_data }))
        {
            return vec![e.to_string()];
        }
        let remove_data = remove_data || journal.removing == Some(true);
        let mut problems = Vec::new();
        for record in journal.intents.iter().rev() {
            if let Record::Intent {
                action,
                previous,
                created_keys,
            } = record
            {
                if let Err(e) = self.undo_action(action, previous, created_keys, remove_data) {
                    problems.push(format!("{name}: {e}"));
                }
                on_step();
            }
        }
        for record in &journal.intents {
            if let Record::Intent {
                action, previous, ..
            } = record
            {
                if let Some(p) = self.absent_problem(action, previous, remove_data) {
                    problems.push(format!("{name}: {p}"));
                }
            }
        }
        if problems.is_empty() {
            if let Err(e) = self.host.remove_file(&jp) {
                problems.push(format!("{name}: journal: {e}"));
            }
            let journals = self.paths.journals();
            let _ = self.host.remove_dir_if_empty(&journals);
            let parents = self.parents_file();
            let made: Vec<PathBuf> = if self.host.exists(&journals) {
                Vec::new()
            } else {
                // The last unit is gone: also the `Programs` folders Setup made.
                let text = self.host.read(&parents).unwrap_or_default();
                let made = String::from_utf8_lossy(&text)
                    .lines()
                    .map(PathBuf::from)
                    .filter(|p| {
                        check_action(&self.paths, &Action::CreateDir { path: p.clone() }).is_ok()
                    })
                    .collect();
                let _ = self.host.remove_file(&parents);
                made
            };
            for dir in [
                journals.parent().unwrap().to_path_buf(),
                self.paths.root.clone(),
            ]
            .into_iter()
            .chain(made)
            {
                let _ = self.host.remove_dir_if_empty(&dir);
            }
        }
        problems
    }

    fn undo_action(
        &mut self,
        action: &Action,
        previous: &Option<RegValue>,
        created_keys: &[String],
        remove_data: bool,
    ) -> Result<(), SetupError> {
        match action {
            Action::CreateDir { path } => {
                self.host
                    .remove_dir_if_empty(path)
                    .map_err(|e| io_err(path, e))?;
                // A `Programs` folder we made still holds our root (other
                // components): remember it for when the root goes.
                if self.host.exists(path) && !path.starts_with(&self.paths.root) {
                    let parents = self.parents_file();
                    let line = path.display().to_string();
                    let known = self.host.read(&parents).unwrap_or_default();
                    if !String::from_utf8_lossy(&known).lines().any(|l| l == line) {
                        self.host
                            .append_line(&parents, &line)
                            .map_err(|e| io_err(&parents, e))?;
                    }
                }
                Ok(())
            }
            Action::AppRoot { path } => {
                if !self.host.exists(path) {
                    return Ok(());
                }
                for child in self.host.list_dir(path).map_err(|e| io_err(path, e))? {
                    if !remove_data && !owned_name(&child) {
                        continue;
                    }
                    let p = path.join(&child);
                    self.host.remove_tree(&p).map_err(|e| io_err(&p, e))?;
                }
                self.host
                    .remove_dir_if_empty(path)
                    .map_err(|e| io_err(path, e))
            }
            Action::WriteFile { path, .. } | Action::Shortcut { path, .. } => {
                if self.host.exists(path) {
                    self.host.remove_file(path).map_err(|e| io_err(path, e))?;
                }
                Ok(())
            }
            Action::SetRegistry { key, name, .. } => {
                let reg = |e: std::io::Error| SetupError::Io(format!("HKCU\\{key} {name}: {e}"));
                // The write may never have happened (refused, or power lost first).
                if self.host.reg_get(key, name).map_err(reg)? != *previous {
                    match previous {
                        Some(v) => self.host.reg_set(key, name, v).map_err(reg)?,
                        None => self.host.reg_delete_value(key, name).map_err(reg)?,
                    }
                }
                for k in created_keys {
                    self.host.reg_delete_key_if_empty(k).map_err(reg)?;
                }
                Ok(())
            }
        }
    }

    fn absent_problem(
        &self,
        action: &Action,
        previous: &Option<RegValue>,
        remove_data: bool,
    ) -> Option<String> {
        let ok = match action {
            Action::CreateDir { .. } => true,
            Action::WriteFile { path, .. } | Action::Shortcut { path, .. } => {
                !self.host.exists(path)
            }
            Action::SetRegistry { key, name, .. } => {
                self.host.reg_get(key, name).ok().as_ref() == Some(previous)
            }
            Action::AppRoot { path } => {
                !self.host.exists(path)
                    || self.host.list_dir(path).is_ok_and(|children| {
                        children.iter().all(|c| !remove_data && !owned_name(c))
                    })
            }
        };
        (!ok).then(|| format!("still present after removal: {action:?}"))
    }
}

/// The release id in a `current.json`.
fn release_of(pointer: &[u8]) -> Option<String> {
    serde_json::from_slice::<serde_json::Value>(pointer)
        .ok()
        .and_then(|v| v["release"].as_str().map(str::to_owned))
        .filter(|r| r.len() == 64 && r.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Setup's and the Updater's own names in an app folder (see the
/// Updater's `Layout`): releases, staging, the pointer and its temp files,
/// and the stable launcher.
pub(crate) fn owned_name(name: &str) -> bool {
    matches!(
        name,
        "releases" | "staging" | "current.json" | "launch.exe" | "launch.json" | LOGO_FILE
    ) || (name.starts_with(".current-") && name.ends_with(".tmp"))
}

/// Semver-ish "a < b" on the numeric `major.minor.patch` core.
fn version_lt(a: &str, b: &str) -> bool {
    let core = |v: &str| -> Vec<u64> {
        v.split(['-', '+'])
            .next()
            .unwrap_or_default()
            .split('.')
            .map(|n| n.parse().unwrap_or(0))
            .collect()
    };
    core(a) < core(b)
}

fn remove_unit(name: String, j: &Journal) -> Unit {
    Unit {
        display: if j.display.is_empty() {
            name.clone()
        } else {
            j.display.clone()
        },
        name,
        op: Op::Remove,
        version: j.version.clone(),
        actions: j.actions(),
        entry: j.entry.clone(),
        requires: Vec::new(),
    }
}
