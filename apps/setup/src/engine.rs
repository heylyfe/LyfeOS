use crate::catalogue::{Catalogue, CORE};
use crate::error::SetupError;
use crate::host::{Host, RegValue};
use crate::journal::{self, Journal, Record, FORMAT};
use crate::plan::{
    check_action, feature_actions, uninstall_entry, Action, Op, Paths, Plan, Source, Unit,
};
use crate::releases::{ReleaseInfo, Releases};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use updater_core::MAX_MANIFEST_BYTES;

/// The launcher binary inside the signed `setup` release (apps/setup/launcher).
pub const LAUNCHER: &str = "bin/launch.exe";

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
}

impl Report {
    pub fn ok(&self) -> bool {
        self.problems.is_empty() && self.rolled_back.is_empty()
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

    fn journal_path(&self, name: &str) -> PathBuf {
        self.paths.journals().join(format!("{name}.jsonl"))
    }

    fn journals(&self) -> Result<BTreeMap<String, Journal>, SetupError> {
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

    fn committed(&self) -> Result<BTreeMap<String, Journal>, SetupError> {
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

    fn release(&self, bundle: &Path, id: &str) -> Result<(Vec<u8>, ReleaseInfo), SetupError> {
        let err = |message: String| SetupError::Release {
            component: id.to_owned(),
            message,
        };
        let path = bundle.join(id).join("release.json");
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
        let (_, info) = self.release(bundle, CORE)?;
        let err = |message: &str| SetupError::Release {
            component: CORE.to_owned(),
            message: message.to_owned(),
        };
        let file = info
            .files
            .iter()
            .find(|f| f.path == "catalogue.json")
            .ok_or_else(|| err("the signed release has no catalogue.json"))?;
        let path = bundle.join(CORE).join("payload").join("catalogue.json");
        let bytes = self.host.read(&path).map_err(|e| io_err(&path, e))?;
        if bytes.len() as u64 != file.size || sha_hex(&bytes) != file.sha256 {
            return Err(err("catalogue.json does not match the signed release"));
        }
        Catalogue::from_json(&bytes)
    }

    /// Setup never adopts a folder it did not create: undoing an app root
    /// empties it. Only a `data` folder kept from an earlier uninstall is allowed.
    fn refuse_foreign(&self, app: &Path) -> Result<(), SetupError> {
        if !self.host.exists(app) {
            return Ok(());
        }
        let foreign: Vec<String> = self
            .host
            .list_dir(app)
            .map_err(|e| io_err(app, e))?
            .into_iter()
            .filter(|n| n != "data")
            .collect();
        if foreign.is_empty() {
            Ok(())
        } else {
            Err(SetupError::Unsafe(format!(
                "{} already holds files Setup did not install ({}); move them first",
                app.display(),
                foreign.join(", ")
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
            if c.exe.is_some() && launcher.is_none() {
                let (_, setup) = self.release(bundle, CORE)?;
                let file = setup.files.into_iter().find(|f| f.path == LAUNCHER);
                launcher = Some(file.ok_or_else(|| SetupError::Release {
                    component: CORE.to_owned(),
                    message: format!("the signed release has no {LAUNCHER}"),
                })?);
            }
            let (envelope, info) = self.release(bundle, &c.id)?;
            let app = self.paths.app_root(&c.id);
            self.refuse_foreign(&app)?;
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
                        source: Source::Bundle(join_rel(
                            &bundle.join(CORE).join("payload"),
                            LAUNCHER,
                        )),
                        size: file.size,
                        sha256: file.sha256.clone(),
                    });
                    actions.push(Action::WriteFile {
                        path: app.join("launch.json"),
                        size: config.len() as u64,
                        sha256: sha_hex(config.as_bytes()),
                        source: Source::Text(config),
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
            bytes += actions
                .iter()
                .map(|a| match a {
                    Action::WriteFile { size, .. } => *size,
                    _ => 0,
                })
                .sum::<u64>();
            let mut requires = c.depends.clone();
            if c.id != CORE {
                requires.push(CORE.to_owned());
            }
            units.push(Unit {
                name: c.id.clone(),
                op: Op::Install,
                version: info.version,
                actions,
                entry,
                requires,
            });
        }
        self.check_space(bytes)?;
        Ok(Plan {
            units,
            remove_data: false,
            bytes,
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
        let hash = plan.hash();
        if confirmation != hash {
            return Err(SetupError::PlanNotConfirmed);
        }
        for unit in &plan.units {
            for action in &unit.actions {
                check_action(&self.paths, action)?;
            }
            let path = self.journal_path(&unit.name);
            let stale = match unit.op {
                Op::Install => self.host.exists(&path),
                Op::Remove => {
                    !self.host.exists(&path) || {
                        let j = journal::read(&self.host, &path)?;
                        !j.committed || j.removing.is_some() || j.actions() != unit.actions
                    }
                }
            };
            if stale {
                return Err(SetupError::StalePlan(format!("{} changed", unit.name)));
            }
        }
        let journals = self.journals()?;
        for (i, unit) in plan.units.iter().enumerate() {
            for required in unit.requires.iter().filter(|_| unit.op == Op::Install) {
                let present = journals
                    .get(required)
                    .is_some_and(|j| j.committed && j.removing.is_none());
                let earlier = plan.units[..i]
                    .iter()
                    .any(|u| u.op == Op::Install && &u.name == required);
                if !present && !earlier {
                    return Err(SetupError::StalePlan(format!(
                        "{} needs {required}, which is not installed",
                        unit.name
                    )));
                }
            }
        }
        self.check_space(plan.bytes)?;

        let mut report = Report::default();
        let mut installed_now: Vec<String> = Vec::new();
        for unit in &plan.units {
            match unit.op {
                Op::Install => match self.install_unit(unit, &hash) {
                    Ok(()) => {
                        installed_now.push(unit.name.clone());
                        report.done.push(unit.name.clone());
                    }
                    Err(problems) => {
                        report.problems.extend(problems);
                        report.done.retain(|n| !installed_now.contains(n));
                        let undo = std::iter::once(unit.name.clone())
                            .chain(installed_now.into_iter().rev());
                        for name in undo {
                            let p = self.undo_unit(&name, false);
                            if p.is_empty() {
                                report.rolled_back.push(name);
                            } else {
                                report.problems.extend(p);
                            }
                        }
                        return Ok(report);
                    }
                },
                Op::Remove => {
                    let p = self.undo_unit(&unit.name, plan.remove_data);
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
        let mut pending: Vec<(String, bool)> = journals
            .into_iter()
            .filter(|(_, j)| !j.committed || j.removing.is_some() || failed_plans.contains(&j.plan))
            .map(|(name, j)| (name, j.removing.unwrap_or(false)))
            .collect();
        // Features before components, dependents before Setup itself.
        pending.sort_by_key(|(name, _)| (!name.contains('.'), name == CORE));
        for (name, remove_data) in pending {
            let p = self.undo_unit(&name, remove_data);
            if p.is_empty() {
                report.done.push(name);
            } else {
                report.problems.extend(p);
            }
        }
        report
    }

    fn install_unit(&mut self, unit: &Unit, hash: &str) -> Result<(), Vec<String>> {
        let jp = self.journal_path(&unit.name);
        let fail = |e: SetupError| vec![format!("{}: {e}", unit.name)];
        let begin = Record::Begin {
            format: FORMAT.to_owned(),
            name: unit.name.clone(),
            version: unit.version.clone(),
            plan: hash.to_owned(),
            entry: unit.entry.clone(),
        };
        journal::append(&mut self.host, &jp, &begin).map_err(fail)?;
        for action in &unit.actions {
            self.do_action(&jp, action).map_err(fail)?;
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
                if self.host.exists(path) {
                    return Ok(());
                }
                journal::append(&mut self.host, jp, &intent(None, vec![]))?;
                self.host.create_dir_all(path).map_err(|e| io_err(path, e))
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
    fn undo_unit(&mut self, name: &str, remove_data: bool) -> Vec<String> {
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
            for dir in [
                journals.clone(),
                journals.parent().unwrap().to_path_buf(),
                self.paths.root.clone(),
            ] {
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
            Action::CreateDir { path } => self
                .host
                .remove_dir_if_empty(path)
                .map_err(|e| io_err(path, e)),
            Action::AppRoot { path } => {
                if !self.host.exists(path) {
                    return Ok(());
                }
                for child in self.host.list_dir(path).map_err(|e| io_err(path, e))? {
                    if child == "data" && !remove_data {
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
                    || self
                        .host
                        .list_dir(path)
                        .is_ok_and(|children| children.iter().all(|c| c == "data" && !remove_data))
            }
        };
        (!ok).then(|| format!("still present after removal: {action:?}"))
    }
}

fn remove_unit(name: String, j: &Journal) -> Unit {
    Unit {
        name,
        op: Op::Remove,
        version: j.version.clone(),
        actions: j.actions(),
        entry: j.entry.clone(),
        requires: Vec::new(),
    }
}
