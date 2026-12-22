use crate::{Change, Extra, EXTRAS, POLICY_KEY, STEPS};
use design_tokens::ui::win32::panel::{self, Event, Panel, Spec, View};
use design_tokens::ui::win32::{wide, IconKind};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::ptr::{null, null_mut};
use std::sync::mpsc::{channel, Receiver};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS,
};
use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_LOCAL_MACHINE, REG_DWORD,
    RRF_RT_REG_DWORD,
};
use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
use windows_sys::Win32::UI::Shell::{
    ShellExecuteExW, ShellExecuteW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};

static SPEC: Spec = Spec {
    class: "LyfeOS.BrowserSetup.Window",
    title: "Browser setup",
    icon: IconKind::Browser,
    size: (680, 500),
    intro: "Brave without the crypto and the VPN, and a bit lighter.",
    fields: &[],
    list: "Brave",
    buttons: &[
        "Clean up Brave",
        "Change selected",
        "Put all back",
        FINISH_LABEL,
    ],
    single: true,
};
const MAIN: usize = 0;
const CHANGE: usize = 1;
const PUT_BACK: usize = 2;
const FINISH: usize = 3;
const FINISH_LABEL: &str = "Finish in Brave";
const DOWNLOAD_PAGE: &str = "https://brave.com/download/";
const WINGET: &[&str] = &[
    "install",
    "--id",
    "Brave.Brave",
    "--exact",
    "--source",
    "winget",
];
const CREATE_NEW_CONSOLE: u32 = 0x10;

struct Window {
    installing: Option<Receiver<bool>>,
    steps: bool,
}

pub fn run() -> Result<(), String> {
    let window = Window {
        installing: None,
        steps: false,
    };
    panel::run(&SPEC, Box::new(window))
}

/// Brave installs for everyone or for one person, always in the same folder.
fn brave() -> Option<PathBuf> {
    ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .into_iter()
        .filter_map(std::env::var_os)
        .map(|root| PathBuf::from(root).join(r"BraveSoftware\Brave-Browser\Application\brave.exe"))
        .find(|path| path.is_file())
}

fn policy(name: &str) -> Option<u32> {
    let (key, name) = (wide(POLICY_KEY), wide(name));
    let (mut value, mut size) = (0u32, size_of::<u32>() as u32);
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut value).cast(),
            &mut size,
        )
    };
    (result == ERROR_SUCCESS).then_some(value)
}

/// Writes the policies. Needs administrator rights.
pub fn apply(change: &Change) -> Result<(), String> {
    let key = wide(POLICY_KEY);
    let mut result = Ok(());
    for (name, value) in change.extras().flat_map(|extra| extra.policies) {
        let name = wide(name);
        let code = unsafe {
            if change.set {
                RegSetKeyValueW(
                    HKEY_LOCAL_MACHINE,
                    key.as_ptr(),
                    name.as_ptr(),
                    REG_DWORD,
                    (&raw const *value).cast(),
                    size_of::<u32>() as u32,
                )
            } else {
                RegDeleteKeyValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), name.as_ptr())
            }
        };
        // Already gone is what putting back asks for.
        if code != ERROR_SUCCESS && (change.set || code != ERROR_FILE_NOT_FOUND) {
            result = Err(format!("Windows error {code}"));
        }
    }
    result
}

/// Starts this program as administrator for one change. Windows asks first.
/// `Ok(false)` when the person said no.
fn apply_as_administrator(change: &Change) -> Result<bool, String> {
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    let (program, args) = (wide(&program.to_string_lossy()), wide(&change.args()));
    let verb = wide("runas");
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        hwnd: unsafe { GetActiveWindow() },
        lpVerb: verb.as_ptr(),
        lpFile: program.as_ptr(),
        lpParameters: args.as_ptr(),
        nShow: SW_HIDE,
        ..Default::default()
    };
    unsafe {
        if ShellExecuteExW(&mut info) == 0 {
            return match GetLastError() {
                ERROR_CANCELLED => Ok(false),
                code => Err(format!("Windows error {code}")),
            };
        }
        // A handful of registry writes, so the window can wait.
        let mut code = 1;
        WaitForSingleObject(info.hProcess, INFINITE);
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        if code == 0 {
            Ok(true)
        } else {
            Err("Windows refused the change".into())
        }
    }
}

fn open_web(address: &str) {
    let (verb, address) = (wide("open"), wide(address));
    unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            address.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
    }
}

impl Panel for Window {
    fn event(&mut self, view: &View, event: Event) {
        match event {
            Event::Start => {
                self.show(view);
                view.say(match brave() {
                    Some(_) => "Brave is on this PC.",
                    None => "Brave is not on this PC yet.",
                });
            }
            Event::Button(MAIN) if brave().is_none() => self.install(view),
            Event::Button(MAIN) => self.change(view, Change::new(true, EXTRAS)),
            Event::Button(PUT_BACK) => self.change(view, Change::new(false, EXTRAS)),
            Event::Button(CHANGE) => match view.selected() {
                Some(row) => self.change_row(view, row),
                None => view.say("Pick a line in the list first."),
            },
            Event::Open(row) => self.change_row(view, row),
            Event::Button(FINISH) => self.finish(view),
            Event::Wake => self.installed(view),
            _ => {}
        }
    }
}

impl Window {
    fn show(&self, view: &View) {
        if self.steps {
            view.set_rows(STEPS.iter().map(|step| (*step, "")));
        } else {
            let state = |extra: &Extra| {
                if extra.is_set(policy) {
                    extra.states.0
                } else {
                    extra.states.1
                }
            };
            view.set_rows(EXTRAS.iter().map(|extra| (extra.name, state(extra))));
        }
        let idle = self.installing.is_none();
        let there = brave().is_some();
        view.set_button(
            MAIN,
            if there {
                SPEC.buttons[MAIN]
            } else {
                "Install Brave"
            },
        );
        view.set_button(
            FINISH,
            if self.steps {
                "Show extras"
            } else {
                FINISH_LABEL
            },
        );
        view.enable(MAIN, idle && !(there && self.steps));
        view.enable(CHANGE, !self.steps);
        view.enable(PUT_BACK, !self.steps);
        view.enable(FINISH, there);
    }

    fn change_row(&mut self, view: &View, row: usize) {
        if let Some(extra) = EXTRAS.get(row).filter(|_| !self.steps) {
            self.change(view, Change::new(!extra.is_set(policy), [extra]));
            view.select(row);
        }
    }

    fn change(&mut self, view: &View, change: Change) {
        if change.extras().all(|extra| {
            if change.set {
                extra.is_set(policy)
            } else {
                extra
                    .policies
                    .iter()
                    .all(|(name, _)| policy(name).is_none())
            }
        }) {
            view.say(if change.set {
                "This is already done."
            } else {
                "Nothing to put back."
            });
            return;
        }
        let names: Vec<_> = change
            .extras()
            .map(|extra| {
                if change.set {
                    format!("{}: {}", extra.name, extra.states.0)
                } else {
                    extra.name.to_string()
                }
            })
            .collect();
        let (title, note) = if change.set {
            (
                "Change this in Brave?",
                "Brave's menu will then say \"Managed by your organization\". That is only this setting. You can put everything back here at any time.",
            )
        } else {
            (
                "Go back to Brave's own settings?",
                "This removes what this window changed.",
            )
        };
        let question = format!(
            "{title}\n\n{}\n\nWindows asks for permission once, because it is a setting for the whole PC. {note}",
            names.join("\n")
        );
        if !view.confirm(&question) {
            return;
        }
        let result = apply_as_administrator(&change);
        self.show(view);
        view.say(&match result {
            Ok(true) if change.set => "Done. Close Brave and open it again to see it.".into(),
            Ok(true) => "Put back. Close Brave and open it again to see it.".into(),
            Ok(false) => "Nothing changed.".into(),
            Err(error) => format!("Could not change every setting: {error}."),
        });
    }

    fn install(&mut self, view: &View) {
        if self.installing.is_some()
            || !view.confirm("Install Brave with WinGet?\n\nWinGet opens its own window and shows the progress there. Afterwards Brave keeps itself up to date.")
        {
            return;
        }
        let (sender, receiver) = channel();
        let waker = view.waker();
        self.installing = Some(receiver);
        self.show(view);
        view.say("Installing in the WinGet window");
        std::thread::spawn(move || {
            let started = Command::new("winget")
                .args(WINGET)
                .creation_flags(CREATE_NEW_CONSOLE)
                .status()
                .is_ok();
            let _ = sender.send(started);
            waker.wake();
        });
    }

    fn installed(&mut self, view: &View) {
        let Some(started) = self
            .installing
            .as_ref()
            .and_then(|work| work.try_recv().ok())
        else {
            return;
        };
        self.installing = None;
        self.show(view);
        // Whether Brave is there now says more than the exit code.
        if brave().is_some() {
            view.say("Brave is installed. Next: press Clean up Brave.");
        } else if started {
            view.say("Brave is not installed. Press Install Brave to try again.");
        } else {
            open_web(DOWNLOAD_PAGE);
            view.say("WinGet is missing, so Brave's own download page is open instead.");
        }
    }

    fn finish(&mut self, view: &View) {
        self.steps = !self.steps;
        self.show(view);
        if !self.steps {
            view.say("");
            return;
        }
        let opened = brave().is_some_and(|path| Command::new(path).spawn().is_ok());
        view.say(if opened {
            "Brave is opening. Follow the steps above."
        } else {
            "Open Brave, then follow the steps above."
        });
    }
}
