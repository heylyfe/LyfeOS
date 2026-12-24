//! LyfeOS Search - a lightweight, keyboard-first launcher for apps, files and
//! settings.

// Release builds are GUI-subsystem so launching from Explorer never flashes a
// console. Debug builds keep the console for tests, logs and `--help`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ui;

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Instant;

use ui::app::{App, AppOptions};
use ui::config::Config;
use ui::log::Log;
use ui::win32::*;

const GWLP_USERDATA: i32 = -21;

#[derive(Default)]
struct Cli {
    hidden: bool,
    show: bool,
    config: Option<PathBuf>,
    test_script: Option<PathBuf>,
    log: Option<PathBuf>,
    dry_run: bool,
    debug: bool,
    toggle: bool,
    no_everything: bool,
    query: Option<String>,
    everything_hwnd: Option<isize>,
    dpi: Option<i32>,
}

fn parse_args() -> Cli {
    let mut cli = Cli::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--hidden" => cli.hidden = true,
            "--show" => cli.show = true,
            "--toggle" => (cli.show, cli.toggle) = (true, true),
            "--config" => cli.config = args.next().map(PathBuf::from),
            "--test-script" => cli.test_script = args.next().map(PathBuf::from),
            "--log" | "--test-log" => cli.log = args.next().map(PathBuf::from),
            "--dry-run" => cli.dry_run = true,
            "--debug" => cli.debug = true,
            "--no-everything" => cli.no_everything = true,
            "--query" => cli.query = args.next(),
            "--everything-hwnd" => {
                cli.everything_hwnd = args.next().and_then(|text| parse_hwnd(&text))
            }
            "--dpi" => cli.dpi = args.next().and_then(|text| text.parse().ok()),
            "--help" | "-h" => {
                println!(
                    "LyfeOS Search\n\n\
                     Usage: lyfe-search.exe [options]\n\n\
                     Options:\n\
                       --hidden          start in the background (hotkey only)\n\
                       --show            show the window even if the config says otherwise\n\
                       --toggle          the same, or hide it when it is open\n\
                       --config PATH     configuration file\n\
                       --query TEXT      prefill the search box\n\
                       --no-everything   ignore a running Everything index\n\
                       --everything-hwnd N  connect to a specific Everything IPC window (diagnostics)\n\
                       --dpi N           render at a simulated DPI (48-384, diagnostics/tests)\n\
                       --debug           show latency details in the footer\n\
                       --test-script P   run a scripted GUI test\n\
                       --log PATH        write diagnostics to a file\n\
                       --dry-run         do not launch anything (for tests)\n"
                );
                std::process::exit(0);
            }
            other => eprintln!("ignoring unknown argument {other:?}"),
        }
    }
    cli
}

fn parse_hwnd(text: &str) -> Option<isize> {
    match text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        Some(hex) => isize::from_str_radix(hex, 16).ok(),
        None => text.parse().ok(),
    }
}

fn main() -> std::process::ExitCode {
    let started = Instant::now();
    let cli = parse_args();
    // Scripted GUI runs are test instances: give each process its own
    // single-instance mutex and window class so parallel test suites (and a
    // real launcher the user may be running) never collide. Production keeps
    // the shared instance.
    let test_suffix = if cli.test_script.is_some() {
        format!(".test.{}", std::process::id())
    } else {
        String::new()
    };

    // Single instance: focus the existing launcher instead of starting a
    // second hotkey/tray owner.
    let mutex_name = wide(&format!("Local\\LyfeOS.Search{test_suffix}"));
    let mutex = unsafe { CreateMutexW(std::ptr::null_mut(), 0, mutex_name.as_ptr()) };
    if mutex != 0 && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        let class = wide(&format!("LyfeSearchWindow{test_suffix}"));
        let existing = unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) };
        if existing != 0 {
            let message = if cli.toggle { WM_HOTKEY } else { WM_APP_SHOW };
            unsafe { PostMessageW(existing, message, 0, 0) };
        }
        return std::process::ExitCode::SUCCESS;
    }

    unsafe {
        if SetProcessDpiAwarenessContext(-4) == 0 {
            SetProcessDPIAware();
        }
    }

    let config_path = cli.config.clone().or_else(Config::path);
    let (mut config, warnings) = Config::load(config_path.as_deref());
    if cli.no_everything {
        config.enable_everything = false;
    }
    let show_on_start = config.show_on_start;
    let log = Log::create(cli.log.as_deref());
    for warning in warnings {
        log.write(format!("CONFIG {warning}"));
    }

    let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
    let class = wide(&format!("LyfeSearchWindow{test_suffix}"));
    unsafe {
        let wnd_class = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW | CS_DBLCLKS | CS_DROPSHADOW,
            lpfnWndProc: Some(ui::app::wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: instance,
            hIcon: 0,
            hCursor: LoadCursorW(0, IDC_ARROW as usize as *const u16),
            hbrBackground: 0,
            lpszMenuName: std::ptr::null(),
            lpszClassName: class.as_ptr(),
        };
        RegisterClassW(&wnd_class);
    }

    let title = wide("Search");
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            120,
            120,
            760,
            520,
            0,
            0,
            instance,
            std::ptr::null_mut(),
        )
    };
    if hwnd == 0 {
        return std::process::ExitCode::FAILURE;
    }

    let options = AppOptions {
        config,
        dry_run: cli.dry_run,
        debug: cli.debug,
        log: log.clone(),
        config_path,
        started,
        everything_hwnd: cli.everything_hwnd,
        force_dpi: cli.dpi,
        test_mode: cli.test_script.is_some(),
        offscreen: cli.test_script.is_some() && !cli.show,
    };
    let app = Box::into_raw(Box::new(App::new(hwnd, instance, options)));
    log.write(format!("STARTUP app-init {} ms", started.elapsed().as_millis()));
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, app as isize);
        (*app).start();
        if let Some(query) = &cli.query {
            (*app).prime_query(query);
        }
    }

    let mut failed = None;
    if let Some(script) = cli.test_script.clone() {
        failed = Some(unsafe { (*app).start_test(script) });
    }

    // Scripted runs are headless by default: a test must never open a window on
    // the owner's desktop. `--show` remains for explicit manual demos only.
    let show = cli.show || (!cli.hidden && show_on_start && cli.test_script.is_none());
    unsafe {
        if show {
            (*app).show();
        } else {
            ShowWindow(hwnd, SW_HIDE);
        }
    }

    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, 0, 0, 0) > 0 {
            if !ui::app::pre_translate(hwnd, &message) {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        drop(Box::from_raw(app));
    }

    match failed {
        Some(flag) if flag.load(Ordering::SeqCst) => std::process::ExitCode::FAILURE,
        _ => std::process::ExitCode::SUCCESS,
    }
}
