//! setup.exe: pick apps, install, uninstall, repair and check LyfeOS, per
//! user and without admin rights. All the work is done by the `setup`
//! library (docs/setup/DESIGN.md); this is the plain-language front end.
#![cfg_attr(not(windows), allow(dead_code))]

mod companion;
mod welcome;

use settings::{PerUserConfigBackend, JARVIS_PILL_COMPANION, STARTUP_SETTING};
use setup::{
    human_size, Catalogue, Finding, Host, Op, Phase, Plan, Releases, Report, Setup, SetupError,
    Unit, UpdateRow, CORE,
};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

const HELP: &str = "\
LyfeOS Setup

  setup                          pick apps to install (and update what's there)
  setup try [apps] [--minutes N] try apps for 15 minutes, nothing is installed
  setup update [apps]            update installed apps from this pack
  setup install [apps] [--launch]
  setup uninstall [apps] [--remove-folder]   no apps = everything
  setup features <app> [--on f..] [--off f..]
  setup repair [apps]            no apps = whatever the check finds damaged
  setup check [--clean]          report anything odd; --clean tidies leftovers
  setup list

  --yes          do not ask before changing anything
  --fresh        install on a new PC made with the LyfeOS USB stick: the
                 welcome questions, then everything (docs/setup/USB.md)
  --from <dir>   install media (default: the folder setup.exe is in)
  --plain        no animation on the welcome screen

Your data and files you put in app folders are kept unless you use
--remove-folder. Only turning off Windows tracking needs admin rights.";

/// What `--fresh` starts with Windows. Settings > Apps can switch each one off.
const FRESH_STARTUP: [&str; 3] = ["session", "helper", "launcher"];

/// Set by Ctrl+C: an install in progress is rolled back cleanly.
static CANCEL: AtomicBool = AtomicBool::new(false);
/// Ctrl+C is caught only while applying; at a question it just quits.
static APPLYING: AtomicBool = AtomicBool::new(false);
/// A trial runs.
static TRYING: AtomicBool = AtomicBool::new(false);
/// Setup's own window is being closed during a trial: tidy up fast, ask nothing.
static CLOSING: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Default, PartialEq)]
struct Args {
    command: String,
    apps: Vec<String>,
    on: Vec<String>,
    off: Vec<String>,
    yes: bool,
    remove_folder: bool,
    launch: bool,
    clean: bool,
    plain: bool,
    fresh: bool,
    minutes: Option<u64>,
    from: Option<PathBuf>,
    /// Running from a %TEMP% copy so Setup can remove its own files.
    temp_copy: bool,
}

fn parse(args: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut out = Args {
        command: "install".into(),
        ..Args::default()
    };
    let mut list = None::<&str>;
    let mut args = args.into_iter();
    let mut first = true;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--yes" | "-y" => out.yes = true,
            "--remove-folder" => out.remove_folder = true,
            "--launch" => out.launch = true,
            "--clean" => out.clean = true,
            "--plain" => out.plain = true,
            "--fresh" => out.fresh = true,
            "--temp-copy" => out.temp_copy = true,
            "--from" => out.from = Some(args.next().ok_or("--from needs a folder")?.into()),
            "--minutes" => {
                let minutes = args.next().and_then(|n| n.parse().ok());
                out.minutes = Some(
                    minutes
                        .filter(|n| (1..=120).contains(n))
                        .ok_or("--minutes needs a number from 1 to 120")?,
                );
            }
            "--on" => list = Some("on"),
            "--off" => list = Some("off"),
            "-h" | "--help" | "/?" => out.command = "help".into(),
            a if a.starts_with('-') => return Err(format!("unknown option {a}")),
            "install" | "uninstall" | "modify" | "features" | "repair" | "check" | "list"
            | "update" | "try" | "help"
                if first =>
            {
                out.command = arg;
            }
            _ => match list {
                Some("on") => out.on.push(arg),
                Some(_) => out.off.push(arg),
                None => out.apps.push(arg),
            },
        }
        first = false;
    }
    if out.command == "features" && out.apps.len() != 1 {
        return Err(
            "features needs exactly one app, e.g. setup features explorer --on open-with".into(),
        );
    }
    Ok(out)
}

/// Picker answer: numbers or ids separated by spaces or commas. Empty = all.
fn pick(answer: &str, choices: &[String]) -> Result<Vec<String>, String> {
    if answer.trim().is_empty() {
        return Ok(choices.to_vec());
    }
    answer
        .split([' ', ','])
        .filter(|s| !s.is_empty())
        .map(|s| match s.parse::<usize>() {
            Ok(n) if (1..=choices.len()).contains(&n) => Ok(choices[n - 1].clone()),
            _ if choices.iter().any(|c| c == s) => Ok(s.to_owned()),
            _ => Err(format!("'{s}' is not on the list")),
        })
        .collect()
}

struct Ui<'a> {
    input: &'a mut dyn BufRead,
    out: &'a mut dyn Write,
    yes: bool,
}

impl Ui<'_> {
    fn say(&mut self, line: impl AsRef<str>) {
        let _ = writeln!(self.out, "{}", line.as_ref());
    }

    /// `None` when there is no answer (input closed or unreadable).
    fn ask(&mut self, question: &str) -> Option<String> {
        let _ = write!(self.out, "{question} ");
        let _ = self.out.flush();
        let mut line = String::new();
        match self.input.read_line(&mut line) {
            Ok(n) if n > 0 => Some(line.trim().to_owned()),
            _ => None,
        }
    }

    /// `default_yes`: what Enter means.
    fn confirm(&mut self, question: &str, default_yes: bool) -> bool {
        if self.yes {
            return true;
        }
        let hint = if default_yes { "[Y/n]" } else { "[y/N]" };
        // No answer is never a yes: nothing changes unless someone said so.
        match self
            .ask(&format!("{question} {hint}"))
            .map(|a| a.to_lowercase())
        {
            None => false,
            Some(a) if a.is_empty() => default_yes,
            // "o" is the French oui.
            Some(a) => a.starts_with(['y', 'o']),
        }
    }
}

/// The apps that a repair installs again, without Setup itself.
#[cfg_attr(not(windows), allow(dead_code))]
fn repaired(plan: &Plan) -> impl Iterator<Item = &Unit> {
    plan.units
        .iter()
        .filter(|u| u.op == Op::Install && !u.name.contains('.') && u.name != CORE)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn starts_with_windows(plan: &Plan, id: &str) -> bool {
    let feature = format!("{id}.startup");
    plan.units
        .iter()
        .any(|u| u.op == Op::Install && u.name == feature)
}

/// Whether Settings, just installed, did what `option` says. `None` when it is
/// not in the plan or did not start.
fn ask_settings(plan: &Plan, option: &str) -> Option<bool> {
    let unit = plan.units.iter().find(|u| u.name == "settings")?;
    // Not through its launcher, which ends before Settings does.
    let exe = setup_launcher::resolve(unit.entry.as_ref()?.parent()?).ok()?;
    let mut settings = std::process::Command::new(exe);
    Some(settings.arg(option).status().ok()?.success())
}

/// On a new Windows: Recovery looks for the person's things on the other drives,
/// and opens its window only when they are there.
fn offer_things(plan: &Plan) {
    let recovery = plan.units.iter().find(|u| u.name == "recovery");
    let folder = recovery.and_then(|u| u.entry.as_ref()?.parent());
    if let Some(Ok(exe)) = folder.map(setup_launcher::resolve) {
        // Without it the button in Recovery still does the same.
        let _ = std::process::Command::new(exe).arg("offer").spawn();
    }
}

/// Draws the progress bar. `false` cancels.
fn show_progress(p: &setup::Progress) -> bool {
    let verb = match p.phase {
        Phase::Installing => "Installing",
        Phase::Removing => "Removing",
        Phase::RollingBack => "Undoing",
    };
    let filled = p.done * 24 / p.total.max(1);
    eprint!(
        "\r[{}{}] {:>3}%  {verb} {:<30}",
        "#".repeat(filled),
        ".".repeat(24 - filled),
        p.done * 100 / p.total.max(1),
        p.unit
    );
    !CANCEL.load(Ordering::SeqCst)
}

struct App<'a, H: Host, R: Releases> {
    setup: Setup<H, R>,
    media: Option<PathBuf>,
    ui: Ui<'a>,
    /// How the welcome rose is drawn (reduced motion, console abilities).
    look: welcome::Look,
    /// True once a key was pressed: skips the rest of the bloom.
    key_pressed: fn() -> bool,
}

impl<H: Host, R: Releases> App<'_, H, R> {
    fn media(&self) -> Result<PathBuf, String> {
        self.media.clone().ok_or_else(|| {
            "no install media: run the setup.exe from the LyfeOS pack, or use --from <folder>"
                .into()
        })
    }

    /// The media's catalogue, else the one installed with Setup.
    fn catalogue(&self) -> Result<Catalogue, SetupError> {
        match &self.media {
            Some(m) => self.setup.load_catalogue(m),
            None => self.setup.load_installed_catalogue(),
        }
    }

    fn prefs_path(&self) -> PathBuf {
        self.setup
            .paths
            .app_root(CORE)
            .join("data")
            .join("preferences.json")
    }

    /// First run only: the rose, then language, theme, code colours and the
    /// companion.
    fn welcome(&mut self) -> Option<welcome::Prefs> {
        if self.ui.yes || self.prefs_path().exists() {
            return None;
        }
        let key = self.key_pressed;
        welcome::bloom(&mut *self.ui.out, self.look, &mut || key());
        let ui = std::cell::RefCell::new(&mut self.ui);
        let mut prefs = welcome::questions(
            &mut |line| ui.borrow_mut().say(line),
            &mut |q| ui.borrow_mut().ask(q),
            !self.look.motion,
        );
        prefs.companion = companion::question(
            &mut |text| {
                let ui = &mut *ui.borrow_mut();
                let _ = write!(ui.out, "{text}");
                let _ = ui.out.flush();
            },
            &mut |q| ui.borrow_mut().ask(q),
            &prefs.language,
            self.look,
        );
        Some(prefs)
    }

    /// The single update screen: every installed app, what this pack has,
    /// one question. `quiet`: say nothing when there is nothing to update.
    fn update_all(&mut self, only: &[String], quiet: bool) -> Result<bool, String> {
        let s = |e: SetupError| e.to_string();
        let media = self.media()?;
        let cat = self.setup.load_catalogue(&media).map_err(s)?;
        let rows: Vec<UpdateRow> = self
            .setup
            .updates(&cat, Some(&media))
            .map_err(s)?
            .into_iter()
            .filter(|r| only.is_empty() || only.contains(&r.id))
            .collect();
        let todo: Vec<&UpdateRow> = rows.iter().filter(|r| r.has_update()).collect();
        if quiet && todo.is_empty() {
            return Ok(true);
        }
        self.ui.say("Updates");
        for r in &rows {
            self.ui.say(format!("  {}", r.describe()));
        }
        if todo.is_empty() {
            self.ui.say("Everything is up to date with this pack.");
            return Ok(true);
        }
        #[cfg(windows)]
        if session_core::game_runs() {
            self.ui
                .say("Updates wait while a game runs or Game mode is on. Nothing was changed.");
            return Ok(quiet);
        }
        let question = format!(
            "Update {} app(s)? Data and settings stay; the old version is kept to go back to.",
            todo.len()
        );
        if !self.ui.confirm(&question, true) {
            self.ui.say("Nothing was changed.");
            return Ok(quiet);
        }
        let mut ok = true;
        for r in todo {
            #[cfg(windows)]
            if session_core::game_runs() {
                self.ui
                    .say("  A game started, so the rest wait. Run this again after it.");
                break;
            }
            match self.setup.update_app(&r.id, &media) {
                Ok(v) => {
                    self.ui.say(format!("  {} is now {v}.", r.name));
                    #[cfg(windows)]
                    self.change_over(r);
                }
                Err(e) => {
                    ok = false;
                    self.ui.say(format!(
                        "  {} was not updated and still works as before: {e}",
                        r.name
                    ));
                }
            }
        }
        Ok(ok)
    }

    /// An open app still runs its old version.
    #[cfg(windows)]
    fn change_over(&mut self, app: &UpdateRow) {
        use setup::ChangeOver;
        let root = self.setup.paths.app_root(&app.id);
        let Some(running) = setup::Running::find(&root) else {
            return;
        };
        let name = &app.name;
        let question = format!("  {name} is open. Close it and open it again?");
        let change = if !running.stays() && self.ui.confirm(&question, true) {
            setup::change_over(&root)
        } else {
            ChangeOver::StillOpen
        };
        self.ui.say(match change {
            ChangeOver::NotOpen => format!("  {name} was closed meanwhile."),
            ChangeOver::OpenAgain => format!("  {name} is open again."),
            ChangeOver::StillOpen => {
                format!("  {name} is still the old version. Exit it, or sign out, to change that.")
            }
            ChangeOver::Closed => format!("  {name} closed. Please open it yourself."),
        });
    }

    /// Windows keeps the files of an open app, so open apps are closed for the
    /// repair. Then they open again, with those that start with Windows.
    #[cfg(windows)]
    fn repair_open_apps(&mut self, plan: &Plan) -> Result<bool, String> {
        let apps: Vec<(String, String, PathBuf)> = repaired(plan)
            .map(|u| {
                let root = self.setup.paths.app_root(&u.name);
                (u.name.clone(), u.display.clone(), root)
            })
            .collect();
        let find = |root: &PathBuf| setup::Running::find(root);
        let mut open = Vec::new();
        for (id, name, root) in &apps {
            match find(root) {
                Some(app) if app.stays() => {
                    self.ui
                        .say(format!("{name} is open. Exit it, then run this again."));
                    return Ok(false);
                }
                Some(_) => open.push((id, name, root)),
                None => {}
            }
        }
        if !open.is_empty() {
            let names: Vec<&str> = open.iter().map(|(_, name, _)| name.as_str()).collect();
            let question = format!(
                "Open now: {}. Close them for the repair and open them again after it?",
                names.join(", ")
            );
            if !self.ui.confirm(&question, true) {
                self.ui.say("Nothing was changed.");
                return Ok(false);
            }
        }
        let mut closed = Vec::new();
        let mut stuck = None;
        for (id, name, root) in open {
            let patience = std::time::Duration::from_secs(30);
            if find(root).is_some_and(|app| !app.close(patience)) {
                stuck = Some(name);
                break;
            }
            closed.push(id);
        }
        let done = match stuck {
            Some(name) => {
                self.ui
                    .say(format!("{name} did not close, so nothing was repaired."));
                Ok(false)
            }
            None => self.go(plan),
        };
        for (id, name, root) in &apps {
            let starts = matches!(done, Ok(true)) && starts_with_windows(plan, id);
            if (closed.contains(&id) || starts)
                && find(root).is_none()
                && setup::reopen(root).is_err()
            {
                self.ui.say(format!(
                    "{name} did not open again. Please open it yourself."
                ));
            }
        }
        done
    }

    fn components(&self) -> Result<Vec<String>, SetupError> {
        Ok(self
            .setup
            .installed()?
            .into_iter()
            .map(|i| i.name)
            .filter(|n| !n.contains('.'))
            .collect())
    }

    fn run(&mut self, args: &Args) -> Result<bool, String> {
        let s = |e: SetupError| e.to_string();
        // Always tidy up after an interruption first, then offer to finish.
        let report = self.setup.recover();
        for p in &report.problems {
            self.ui.say(format!("Could not tidy up: {p}"));
        }
        // An older Updates window may have switched an app to a renamed program.
        if let Err(e) = self.setup.relink_all() {
            self.ui.say(format!("Could not tidy up: {e}"));
        }
        if !report.interrupted.is_empty() {
            self.ui.say(format!(
                "Setup was interrupted last time while installing {}. What it had written is removed.",
                report.interrupted.join(", ")
            ));
            if self.media.is_some() && self.ui.confirm("Finish installing now?", true) {
                let ids: Vec<&str> = report.interrupted.iter().map(|s| s.as_str()).collect();
                let cat = self.catalogue().map_err(s)?;
                let plan = self
                    .setup
                    .plan_install(&cat, &self.media()?, &ids)
                    .map_err(s)?;
                if !self.go(&plan)? {
                    return Ok(false);
                }
            }
        }

        match args.command.as_str() {
            "help" => {
                self.ui.say(HELP);
                Ok(true)
            }
            "list" => {
                let cat = self.catalogue().map_err(s)?;
                let installed = self.components().map_err(s)?;
                for c in &cat.components {
                    let mark = if installed.contains(&c.id) {
                        "installed"
                    } else {
                        ""
                    };
                    self.ui.say(format!("  {:<12} {:<20} {mark}", c.id, c.name));
                }
                Ok(true)
            }
            "install" | "modify" if self.media.is_none() && args.apps.is_empty() => {
                // Opened from the Start menu or Apps & Features: no media here.
                self.ui.say(HELP);
                self.ui
                    .say("\nTo add apps, run setup.exe from the LyfeOS pack.");
                Ok(true)
            }
            "update" => self.update_all(&args.apps, false),
            "try" => match self.try_apps(&args.apps, args.minutes)? {
                Some(apps) => self.run(&Args {
                    command: "install".into(),
                    apps,
                    ..Args::default()
                }),
                None => Ok(true),
            },
            "install" | "modify" => {
                let media = self.media()?;
                let cat = self.setup.load_catalogue(&media).map_err(s)?;
                let mut apps = args.apps.clone();
                let mut prefs = None;
                if apps.is_empty() {
                    let installed = self.components().map_err(s)?;
                    if installed.is_empty() {
                        prefs = self.welcome();
                        // The person chose LyfeOS when they made the stick.
                        self.ui.yes |= args.fresh;
                    } else if !self.ui.yes {
                        // A newer pack: offer its updates first, on one screen.
                        self.update_all(&[], true)?;
                    }
                    let choices: Vec<String> = cat
                        .components
                        .iter()
                        .filter(|c| c.id != CORE && !installed.contains(&c.id))
                        .map(|c| c.id.clone())
                        .collect();
                    if choices.is_empty() {
                        self.ui
                            .say("Everything on this media is already installed.");
                        return Ok(true);
                    }
                    if !self.ui.yes {
                        self.ui.say("Which apps? Everything they need comes along.");
                        for (i, id) in choices.iter().enumerate() {
                            let name = &cat.get(id).expect("listed").name;
                            self.ui.say(format!("  {}. {name}", i + 1));
                        }
                        self.ui
                            .say("Not sure yet? Type try: 15 minutes, nothing is installed.");
                    }
                    let answer = if self.ui.yes {
                        String::new()
                    } else {
                        match self.ui.ask("Numbers or names (Enter = all):") {
                            Some(a) => a,
                            None => return Ok(false),
                        }
                    };
                    apps = if answer.trim().eq_ignore_ascii_case("try") {
                        match self.try_apps(&[], None)? {
                            Some(tried) => tried,
                            None => return Ok(true),
                        }
                    } else {
                        pick(&answer, &choices)?
                    };
                }
                let ids: Vec<&str> = apps.iter().map(|s| s.as_str()).collect();
                let plan = self.setup.plan_install(&cat, &media, &ids).map_err(s)?;
                if !self.go(&plan)? {
                    return Ok(false);
                }
                if let Some(prefs) = prefs {
                    if let Err(e) = welcome::save(&self.prefs_path(), &prefs) {
                        self.ui.say(format!("Could not save your choices: {e}"));
                    }
                    for (setting, id) in [
                        (JARVIS_PILL_COMPANION, &prefs.companion),
                        (STARTUP_SETTING, &prefs.startup),
                    ] {
                        let kept = PerUserConfigBackend::default_path()
                            .and_then(|path| companion::keep(&path, setting, id));
                        if let Err(e) = kept {
                            self.ui.say(format!("Could not save your choice: {e}"));
                        }
                    }
                    self.startup_at_next_sign_in(&plan);
                    self.lighter_windows(&plan, &prefs.language, args.fresh);
                }
                if args.fresh {
                    offer_things(&plan);
                    self.start_with_windows(&cat, &plan)?;
                }
                self.offer_launch(&plan, args.launch);
                Ok(true)
            }
            "uninstall" => {
                let cat = self.catalogue().map_err(s)?;
                let apps = if args.apps.is_empty() {
                    self.components().map_err(s)?
                } else {
                    args.apps.clone()
                };
                let ids: Vec<&str> = apps.iter().map(|s| s.as_str()).collect();
                let plan = self
                    .setup
                    .plan_uninstall(&cat, &ids, args.remove_folder)
                    .map_err(s)?;
                let kept = self.setup.kept_files(&plan);
                if !kept.is_empty() {
                    self.ui.say(if args.remove_folder {
                        "These will be deleted too:"
                    } else {
                        "These stay (add --remove-folder to delete them too):"
                    });
                    for k in kept {
                        self.ui.say(format!("  {}", k.display()));
                    }
                }
                self.go(&plan)
            }
            "features" => {
                let cat = self.catalogue().map_err(s)?;
                let on: Vec<&str> = args.on.iter().map(|s| s.as_str()).collect();
                let off: Vec<&str> = args.off.iter().map(|s| s.as_str()).collect();
                if on.is_empty() && off.is_empty() {
                    let c = cat
                        .get(&args.apps[0])
                        .ok_or_else(|| format!("unknown app {}", args.apps[0]))?;
                    let enabled: Vec<String> = self
                        .setup
                        .installed()
                        .map_err(s)?
                        .into_iter()
                        .map(|i| i.name)
                        .collect();
                    for f in &c.features {
                        let on = enabled.contains(&format!("{}.{}", c.id, f.id));
                        self.ui.say(format!(
                            "  {:<14} {:<30} {}",
                            f.id,
                            f.label,
                            if on { "on" } else { "off" }
                        ));
                    }
                    return Ok(true);
                }
                let plan = self
                    .setup
                    .plan_features(&cat, &args.apps[0], &on, &off)
                    .map_err(s)?;
                self.go(&plan)
            }
            "repair" => {
                let media = self.media()?;
                let cat = self.setup.load_catalogue(&media).map_err(s)?;
                let ids: Vec<&str> = args.apps.iter().map(|s| s.as_str()).collect();
                let plan = self.setup.plan_repair(&cat, &media, &ids).map_err(s)?;
                if plan.units.is_empty() {
                    self.ui.say("Nothing is damaged.");
                    return Ok(true);
                }
                #[cfg(windows)]
                return self.repair_open_apps(&plan);
                #[cfg(not(windows))]
                self.go(&plan)
            }
            "check" => {
                let cat = self.catalogue().ok();
                let found = self.setup.check(cat.as_ref()).map_err(s)?;
                if found.is_empty() {
                    self.ui.say("All clear: nothing odd found.");
                    return Ok(true);
                }
                for f in &found {
                    self.ui.say(format!("  {}", f.describe()));
                }
                if found.iter().any(|f| matches!(f, Finding::Broken(_))) {
                    self.ui.say("Run `setup repair` to fix damaged apps.");
                }
                let fixable = found.iter().filter(|f| f.fixable()).count();
                if fixable == 0 {
                    return Ok(true);
                }
                let question = format!(
                    "Tidy up the {fixable} leftover item(s) above? Your files are not touched."
                );
                if !(args.clean || self.ui.confirm(&question, false)) {
                    return Ok(true);
                }
                let problems = self.setup.clean(&found, cat.as_ref()).map_err(s)?;
                for p in &problems {
                    self.ui.say(format!("  {p}"));
                }
                if problems.is_empty() {
                    self.ui.say("Tidied up.");
                }
                Ok(problems.is_empty())
            }
            other => Err(format!("unknown command {other}; try setup --help")),
        }
    }

    /// Shows the plan, asks once, applies it with a progress bar, reports.
    fn go(&mut self, plan: &Plan) -> Result<bool, String> {
        if plan.units.is_empty() {
            self.ui.say("Nothing to do.");
            return Ok(true);
        }
        self.ui.say("Setup will:");
        for line in plan.describe() {
            self.ui.say(format!("  {line}"));
        }
        if plan.bytes > 0 {
            self.ui.say(format!(
                "Needs {} of disk space. No admin rights needed.",
                human_size(plan.bytes)
            ));
        }
        if !self.ui.confirm("Go ahead?", true) {
            self.ui.say("Nothing was changed.");
            return Ok(false);
        }
        CANCEL.store(false, Ordering::SeqCst);
        APPLYING.store(true, Ordering::SeqCst);
        let hash = plan.hash();
        let report = self
            .setup
            .apply_with(plan, &hash, &mut show_progress)
            .map_err(|e| e.to_string());
        APPLYING.store(false, Ordering::SeqCst);
        let report = report?;
        eprintln!();
        self.result(&report);
        Ok(report.ok())
    }

    fn result(&mut self, report: &Report) {
        if report.cancelled {
            self.ui
                .say("Cancelled. Everything Setup had written is removed.");
        } else if report.ok() {
            self.ui.say("Done.");
        } else {
            if !report.rolled_back.is_empty() {
                self.ui
                    .say("That did not work, so Setup put everything back as it was.");
            }
            for p in &report.problems {
                self.ui.say(format!("  {p}"));
            }
            self.ui
                .say("Run `setup check` to see what is left, or try again.");
        }
    }

    /// Runs apps from a temporary folder for a while, then removes them.
    /// Returns the apps to install when the user wants to keep them.
    #[cfg(windows)]
    fn try_apps(
        &mut self,
        wanted: &[String],
        minutes: Option<u64>,
    ) -> Result<Option<Vec<String>>, String> {
        use setup::{Trial, TRIAL_APPS};
        use std::time::{Duration, Instant};
        const LAST_CALL: Duration = Duration::from_secs(120);

        let s = |e: SetupError| e.to_string();
        let media = self.media()?;
        let cat = self.setup.load_catalogue(&media).map_err(s)?;
        let installed = self.components().map_err(s)?;
        let choices: Vec<String> = cat
            .components
            .iter()
            .map(|c| c.id.clone())
            .filter(|id| TRIAL_APPS.contains(&id.as_str()) && !installed.contains(id))
            .collect();
        if choices.is_empty() {
            self.ui
                .say("Every app that can be tried is already installed.");
            return Ok(None);
        }
        let apps = if wanted.is_empty() {
            self.ui.say("Apps to try:");
            for (i, id) in choices.iter().enumerate() {
                let name = &cat.get(id).expect("listed").name;
                self.ui.say(format!("  {}. {name}", i + 1));
            }
            let Some(answer) = self.ui.ask("Numbers or names (Enter = all):") else {
                return Ok(None);
            };
            pick(&answer, &choices)?
        } else {
            if let Some(other) = wanted.iter().find(|id| !choices.contains(id)) {
                return Err(format!(
                    "{other} cannot be tried here. These can: {}",
                    choices.join(", ")
                ));
            }
            wanted.to_vec()
        };

        let length = Duration::from_secs(minutes.unwrap_or(15) * 60);
        self.ui.say(format!(
            "The apps run from a temporary folder for {} minute(s), then they close and the \
             folder is deleted.\nFiles you save are kept. Settings, and text you did not save, \
             are not.",
            length.as_secs() / 60
        ));
        if !self.ui.confirm("Start?", true) {
            return Ok(None);
        }

        let trial = Trial::for_current_user();
        let mut setup = Setup::new(
            setup::SystemHost,
            setup::UpdaterReleases::built_in()?,
            trial.paths(),
        );
        let ids: Vec<&str> = apps.iter().map(String::as_str).collect();
        let mut plan = setup.plan_install(&cat, &media, &ids).map_err(s)?;
        Trial::files_only(&mut plan);
        // From here Ctrl+C, and closing this window, end the trial.
        CANCEL.store(false, Ordering::SeqCst);
        APPLYING.store(true, Ordering::SeqCst);
        TRYING.store(true, Ordering::SeqCst);
        let copied = setup.apply_with(&plan, &plan.hash(), &mut show_progress);
        eprintln!();
        let mut problems = match copied {
            Ok(report) => report.problems,
            Err(e) => vec![e.to_string()],
        };
        let mut open = Vec::new();
        if problems.is_empty() && !CANCEL.load(Ordering::SeqCst) {
            for c in cat.components.iter().filter(|c| apps.contains(&c.id)) {
                match trial.start(&c.id, c.exe.as_deref().unwrap_or_default()) {
                    Ok(app) => open.push(app),
                    Err(e) => problems.push(e),
                }
            }
        }
        for p in &problems {
            self.ui.say(format!("  {p}"));
        }
        let tried = !open.is_empty();
        if tried {
            self.ui
                .say("Have fun. To stop sooner, close the apps or press Ctrl+C here.");
        }
        let end = Instant::now() + length;
        let mut last_call = length > LAST_CALL;
        while !open.is_empty() && !CANCEL.load(Ordering::SeqCst) {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            if last_call && left <= LAST_CALL {
                last_call = false;
                say_last_call();
            }
            open.retain_mut(|app| matches!(app.try_wait(), Ok(None)));
            std::thread::sleep(Duration::from_millis(500));
        }
        let closing = CLOSING.load(Ordering::SeqCst);
        // Windows ends a program five seconds after its console closes.
        let patience = Duration::from_secs(if closing { 1 } else { 20 });
        let ended = trial.end(patience);
        APPLYING.store(false, Ordering::SeqCst);
        TRYING.store(false, Ordering::SeqCst);
        if closing {
            return Ok(None);
        }
        self.trial_ended(ended);
        let question = "Install what you tried?";
        Ok((tried && !self.ui.yes && self.ui.confirm(question, true)).then_some(apps))
    }

    #[cfg(windows)]
    fn trial_ended(&mut self, ended: Result<Option<PathBuf>, String>) {
        match ended {
            Ok(None) => self.ui.say("The trial is over and its folder is deleted."),
            Ok(Some(kept)) => self.ui.say(format!(
                "The trial is over. The files you saved are in {}.",
                kept.display()
            )),
            Err(e) => self.ui.say(format!(
                "The trial is over, but some of it is left. The next start of Setup tries again: {e}"
            )),
        }
    }

    #[cfg(not(windows))]
    fn try_apps(
        &mut self,
        _wanted: &[String],
        _minutes: Option<u64>,
    ) -> Result<Option<Vec<String>>, String> {
        Err("trying apps needs Windows".into())
    }

    /// After the first install only: the picture just chosen, once, on the whole
    /// screen, when the user signs in to Windows again.
    fn startup_at_next_sign_in(&mut self, plan: &Plan) {
        if ask_settings(plan, "--at-next-sign-in") == Some(true) {
            self.ui
                .say("Your startup picture plays once at your next sign-in. Any key skips it.");
        }
    }

    /// After the first install only. Settings does the work and can undo it.
    fn lighter_windows(&mut self, plan: &Plan, language: &str, fresh: bool) {
        if !plan.units.iter().any(|u| u.name == "settings") {
            return;
        }
        let french = language == "fr";
        let say = |en: &'static str, fr: &'static str| if french { fr } else { en };
        for (option, about, question, done, failed) in [
            (
                "--no-tracking",
                say(
                    "Windows sends usage data to Microsoft and shows adverts. LyfeOS can stop both. Windows asks for permission once.",
                    "Windows envoie des données d'utilisation à Microsoft et affiche des publicités. LyfeOS peut arrêter les deux. Windows demande une autorisation.",
                ),
                say(
                    "Turn off Windows tracking and adverts?",
                    "Désactiver le suivi et les publicités de Windows ?",
                ),
                say(
                    "Off. To change it: Settings, Privacy.",
                    "C'est désactivé. Pour changer : Settings, Privacy.",
                ),
                say(
                    "Some of it is still on. Try again in Settings, Privacy.",
                    "Une partie est encore active. Réessayez dans Settings, Privacy.",
                ),
            ),
            (
                "--no-extras",
                say(
                    "These can go: Copilot, Widgets, News, Microsoft 365 (not Word or Excel), Teams, Clipchamp, To Do, Solitaire, Feedback Hub, Power Automate and Dev Home. What you saved in them on this PC goes too. You can get them back from the Store.",
                    "Peuvent partir : Copilot, Widgets, Actualités, Microsoft 365 (pas Word ni Excel), Teams, Clipchamp, To Do, Solitaire, Hub de commentaires, Power Automate et Dev Home. Ce que vous y avez enregistré sur ce PC part aussi. Le Store permet de les récupérer.",
                ),
                say("Remove them?", "Les supprimer ?"),
                say(
                    "Removed. To get one back: Settings, Apps.",
                    "Supprimées. Pour en récupérer une : Settings, Apps.",
                ),
                say(
                    "Some of them stayed. Try again in Settings, Apps.",
                    "Certaines sont restées. Réessayez dans Settings, Apps.",
                ),
            ),
            (
                "--quiet-apps",
                say(
                    "Store apps can keep running in the background. Stopping that saves memory, but their messages and alarms can be missed.",
                    "Les applications du Store peuvent tourner en arrière-plan. Les arrêter économise de la mémoire, mais leurs messages et alarmes peuvent être manqués.",
                ),
                say(
                    "Stop Store apps from running in the background?",
                    "Empêcher les applications du Store de tourner en arrière-plan ?",
                ),
                say(
                    "Stopped. To change it: Settings, Apps.",
                    "C'est fait. Pour changer : Settings, Apps.",
                ),
                say(
                    "Windows kept it as it was. Try again in Settings, Apps.",
                    "Windows n'a rien changé. Réessayez dans Settings, Apps.",
                ),
            ),
            (
                "--print-screen",
                say(
                    "The Print Screen key opens the Snipping Tool of Windows. LyfeOS Screenshot can have it instead.",
                    "La touche Impr. écran ouvre l'Outil Capture de Windows. LyfeOS Screenshot peut la prendre.",
                ),
                say(
                    "Give Print Screen to LyfeOS Screenshot?",
                    "Donner Impr. écran à LyfeOS Screenshot ?",
                ),
                say(
                    "Done. If the key still opens the Snipping Tool, sign out and in once. To change it: Settings, search for Print Screen.",
                    "C'est fait. Si la touche ouvre encore l'Outil Capture, fermez la session et rouvrez-la. Pour changer : Settings, cherchez Print Screen.",
                ),
                say(
                    "Windows kept it as it was. Try again in Settings: search for Print Screen.",
                    "Windows n'a rien changé. Réessayez dans Settings : cherchez Print Screen.",
                ),
            ),
            (
                "--no-edge",
                say(
                    "Only Windows itself can remove Edge. LyfeOS can open the right list for you.",
                    "Seul Windows peut supprimer Edge. LyfeOS peut ouvrir la bonne liste.",
                ),
                say("Remove Edge?", "Supprimer Edge ?"),
                say(
                    "In the list, find Microsoft Edge, press its three dots, then Uninstall.",
                    "Dans la liste, cherchez Microsoft Edge, ses trois points, puis Désinstaller.",
                ),
                say(
                    "Not yet: install another browser first, such as Brave. Then go to Settings, Apps.",
                    "Pas encore : installez d'abord un autre navigateur, comme Brave. Puis Settings, Apps.",
                ),
            ),
        ] {
            // A new PC has no other browser yet, and Edge must stay until then.
            let edge_stays = fresh && option == "--no-edge";
            let nobody_for_it =
                option == "--print-screen" && !plan.units.iter().any(|u| u.name == "screenshot");
            if edge_stays || nobody_for_it {
                continue;
            }
            self.ui.say(about);
            if self.ui.confirm(question, true) {
                let worked = ask_settings(plan, option) == Some(true);
                self.ui.say(if worked { done } else { failed });
            }
        }
    }

    /// On a new PC the parts that hold LyfeOS together start at each sign-in.
    fn start_with_windows(&mut self, cat: &Catalogue, plan: &Plan) -> Result<(), String> {
        for id in FRESH_STARTUP {
            if !plan.units.iter().any(|u| u.name == id) {
                continue;
            }
            let on = self
                .setup
                .plan_features(cat, id, &["startup"], &[])
                .map_err(|e| e.to_string())?;
            self.go(&on)?;
        }
        self.ui
            .say("LyfeOS is ready. Restart once, and it starts with Windows from then on.");
        Ok(())
    }

    fn offer_launch(&mut self, plan: &Plan, launch: bool) {
        let Some(entry) = plan
            .units
            .iter()
            .rev()
            .find(|u| u.name != CORE && u.entry.is_some())
        else {
            return;
        };
        let ask = || format!("Open {} now?", entry.display);
        if launch || (!self.ui.yes && self.ui.confirm(&ask(), true)) {
            let exe = entry.entry.clone().expect("checked");
            if let Err(e) = std::process::Command::new(&exe).spawn() {
                self.ui
                    .say(format!("Could not open {}: {e}", entry.display));
            }
        }
    }
}

/// On top of the apps, because nobody looks at Setup's window by then. It has
/// its own thread, so the clock keeps running.
#[cfg(windows)]
fn say_last_call() {
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONINFORMATION, MB_OK, MB_TOPMOST,
    };
    std::thread::spawn(|| unsafe {
        MessageBoxW(
            None,
            w!("The trial ends in 2 minutes. Save what you want to keep."),
            w!("LyfeOS"),
            MB_OK | MB_ICONINFORMATION | MB_TOPMOST,
        )
    });
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    match windows_main() {
        Ok(true) => std::process::ExitCode::SUCCESS,
        Ok(false) => std::process::ExitCode::FAILURE,
        Err(e) => {
            eprintln!("Setup: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn windows_main() -> Result<bool, String> {
    use setup::{Paths, SystemHost, UpdaterReleases};
    use std::os::windows::process::CommandExt;
    use windows::core::BOOL;
    use windows::Win32::System::Console::{
        GetConsoleProcessList, SetConsoleCtrlHandler, CTRL_BREAK_EVENT, CTRL_CLOSE_EVENT,
        CTRL_C_EVENT,
    };

    let args = parse(std::env::args().skip(1))?;
    let paths = Paths::for_current_user().ok_or("LOCALAPPDATA or APPDATA is not set")?;
    let me = std::env::current_exe().map_err(|e| e.to_string())?;

    // Removing or repairing Setup replaces its own running exe: continue from
    // a %TEMP% copy that deletes itself when done.
    if me.starts_with(&paths.root)
        && !args.temp_copy
        && matches!(
            args.command.as_str(),
            "uninstall" | "repair" | "modify" | "update"
        )
    {
        let copy = std::env::temp_dir().join(format!("LyfeOS-Setup-{}.exe", std::process::id()));
        std::fs::copy(&me, &copy).map_err(|e| e.to_string())?;
        std::process::Command::new(&copy)
            .args(std::env::args_os().skip(1))
            .arg("--temp-copy")
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(true);
    }

    let _lock = setup::lock()?;

    unsafe extern "system" fn on_ctrl(event: u32) -> BOOL {
        let cancel =
            (event == CTRL_C_EVENT || event == CTRL_BREAK_EVENT) && APPLYING.load(Ordering::SeqCst);
        if cancel {
            CANCEL.store(true, Ordering::SeqCst);
        }
        if event == CTRL_CLOSE_EVENT && TRYING.load(Ordering::SeqCst) {
            // Windows ends this program when the handler returns, so give the
            // trial the time that is allowed to remove itself.
            CLOSING.store(true, Ordering::SeqCst);
            CANCEL.store(true, Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_secs(10));
        }
        // Otherwise (at a question, or closing the window) Setup ends as
        // usual; the next start tidies up anything half done.
        cancel.into()
    }
    unsafe { SetConsoleCtrlHandler(Some(on_ctrl), true) }.map_err(|e| e.to_string())?;

    let releases = UpdaterReleases::built_in()?;

    let beside = me.parent().map(PathBuf::from);
    let media = args.from.clone().or_else(|| {
        beside
            .filter(|d| !d.starts_with(&paths.root) && d.join(CORE).join("release.json").is_file())
    });
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let mut out = std::io::stdout();
    let (look, restore) = console_look(args.plain);
    let mut app = App {
        setup: Setup::new(SystemHost, releases, paths),
        media,
        ui: Ui {
            input: &mut input,
            out: &mut out,
            yes: args.yes,
        },
        look,
        key_pressed,
    };
    let left_over = setup::Trial::for_current_user();
    if left_over.is_left_over() {
        app.ui.say("Removing a trial that was cut off.");
        let ended = left_over.end(std::time::Duration::from_secs(20));
        app.trial_ended(ended);
    }
    let result = app.run(&args);
    restore();
    if args.temp_copy {
        // shortcut: a hidden cmd waits ~2 s then deletes this copy; if that
        // fails the file stays in %TEMP%, which Windows Storage Sense clears.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("cmd.exe")
            .raw_arg(format!(
                "/d /c ping -n 3 127.0.0.1 >nul & del /f /q \"{}\"",
                me.display()
            ))
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    let mut ids = [0u32; 4];
    if !args.yes && unsafe { GetConsoleProcessList(&mut ids) } == 1 {
        // The window is ours alone (opened from Apps & Features or Explorer):
        // keep it open so the result can be read.
        let _ = app.ui.ask("Press Enter to close.");
    }
    result
}

/// Whether the rose may move and use colour here, and how to put the
/// console back as it was. Reduced motion follows Windows' "Animation
/// effects" switch (Settings > Accessibility > Visual effects) or --plain.
#[cfg(windows)]
fn console_look(plain: bool) -> (welcome::Look, Box<dyn FnOnce()>) {
    use std::io::IsTerminal;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Console::{
        GetConsoleMode, GetConsoleScreenBufferInfo, GetStdHandle, SetConsoleMode, CONSOLE_MODE,
        CONSOLE_SCREEN_BUFFER_INFO, ENABLE_VIRTUAL_TERMINAL_PROCESSING, STD_OUTPUT_HANDLE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };

    let mut animations = windows::core::BOOL(1);
    let animations = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut animations as *mut _ as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .map_or(true, |()| animations.as_bool());

    let mut before = None::<(HANDLE, CONSOLE_MODE)>;
    let ansi = std::io::stdout().is_terminal()
        && std::env::var_os("NO_COLOR").is_none()
        && unsafe {
            let Ok(out) = GetStdHandle(STD_OUTPUT_HANDLE) else {
                return (
                    welcome::Look {
                        motion: false,
                        ansi: false,
                        size: (0, 0),
                    },
                    Box::new(|| ()) as Box<dyn FnOnce()>,
                );
            };
            let mut mode = CONSOLE_MODE(0);
            GetConsoleMode(out, &mut mode).is_ok()
                && (mode.contains(ENABLE_VIRTUAL_TERMINAL_PROCESSING)
                    || SetConsoleMode(out, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING)
                        .inspect(|()| before = Some((out, mode)))
                        .is_ok())
        };
    // The visible window, so the rose can use all of it.
    let size = unsafe {
        let mut info = CONSOLE_SCREEN_BUFFER_INFO::default();
        GetStdHandle(STD_OUTPUT_HANDLE)
            .and_then(|out| GetConsoleScreenBufferInfo(out, &mut info))
            .map_or((0, 0), |()| {
                let w = info.srWindow;
                (
                    (w.Right - w.Left + 1).max(0) as usize,
                    (w.Bottom - w.Top + 1).max(0) as usize,
                )
            })
    };
    let look = welcome::Look {
        motion: animations && !plain,
        ansi,
        size,
    };
    let restore: Box<dyn FnOnce()> = Box::new(move || {
        if let Some((out, mode)) = before {
            let _ = unsafe { SetConsoleMode(out, mode) };
        }
    });
    (look, restore)
}

/// A key waiting in the console (and eats it), from the C runtime.
#[cfg(windows)]
fn key_pressed() -> bool {
    extern "C" {
        fn _kbhit() -> i32;
        fn _getch() -> i32;
    }
    unsafe {
        let hit = _kbhit() != 0;
        if hit {
            _getch();
        }
        hit
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("setup.exe runs on Windows.");
    std::process::exit(1);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Args {
        parse(s.split_whitespace().map(String::from)).unwrap()
    }

    #[test]
    fn parses_commands_and_options() {
        assert_eq!(p("").command, "install");
        let a = p("uninstall explorer search --remove-folder -y");
        assert_eq!(
            (a.command.as_str(), a.apps.len(), a.remove_folder, a.yes),
            ("uninstall", 2, true, true)
        );
        let a = p("features explorer --on open-with startup --off context-menu");
        assert_eq!((a.on.len(), a.off), (2, vec!["context-menu".to_string()]));
        assert_eq!(
            p("install --from D:\\pack").from,
            Some(PathBuf::from("D:\\pack"))
        );
        // A component called "list" after the command is an app, not a command.
        assert_eq!(p("install list").apps, ["list"]);
        assert!(p("install --fresh").fresh && !p("install --fresh").yes);
        let a = p("try notepad --minutes 5");
        assert_eq!((a.command.as_str(), a.minutes), ("try", Some(5)));
        assert!(parse(["try", "--minutes", "0"].map(String::from)).is_err());
        assert!(parse(["--bogus".to_string()]).is_err());
        assert!(parse(["features".to_string()]).is_err());
    }

    #[test]
    fn a_repair_opens_what_starts_with_windows() {
        let unit = |name: &str, op| Unit {
            name: name.into(),
            display: name.into(),
            op,
            version: "1.0.0".into(),
            actions: Vec::new(),
            entry: None,
            requires: Vec::new(),
        };
        let plan = Plan {
            units: vec![
                unit("helper.startup", Op::Remove),
                unit("helper", Op::Remove),
                unit(CORE, Op::Install),
                unit("helper", Op::Install),
                unit("helper.startup", Op::Install),
                unit("notepad", Op::Install),
                unit("notepad.open-with", Op::Install),
                unit("launcher.startup", Op::Remove),
            ],
            remove_data: false,
            bytes: 0,
        };
        let apps: Vec<_> = repaired(&plan).map(|u| u.name.as_str()).collect();
        assert_eq!(apps, ["helper", "notepad"]);
        assert!(starts_with_windows(&plan, "helper"));
        assert!(!starts_with_windows(&plan, "notepad"));
        assert!(!starts_with_windows(&plan, "launcher"));
    }

    #[test]
    fn a_new_pc_starts_only_apps_that_can_start_with_windows() {
        let apps = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for id in FRESH_STARTUP {
            let text = std::fs::read_to_string(apps.join(id).join("setup-component.json"));
            assert!(text.unwrap().contains(r#""id": "startup""#), "{id}");
        }
    }

    #[test]
    fn no_answer_is_never_a_yes() {
        let (mut input, mut out) = (&b""[..], Vec::new());
        let mut ui = Ui {
            input: &mut input,
            out: &mut out,
            yes: false,
        };
        assert!(!ui.confirm("Go ahead?", true));
        let (mut input, mut out) = (&b"\n"[..], Vec::new());
        let mut ui = Ui {
            input: &mut input,
            out: &mut out,
            yes: false,
        };
        assert!(ui.confirm("Go ahead?", true));
    }

    #[test]
    fn picker_takes_numbers_names_or_enter() {
        let c: Vec<String> = ["storage", "explorer"].map(String::from).into();
        assert_eq!(pick("", &c).unwrap(), c);
        assert_eq!(pick("2", &c).unwrap(), ["explorer"]);
        assert_eq!(pick("storage, 2", &c).unwrap(), c);
        assert!(pick("3", &c).is_err());
        assert!(pick("search", &c).is_err());
    }
}
