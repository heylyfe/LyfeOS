#[cfg_attr(not(windows), allow(dead_code))]
mod view;
#[cfg(windows)]
mod windows;

use daily_core::app::{parse_command, Command, Daily, Response};
use daily_core::clock::ClockNow;
use daily_core::runtime::{system_app, SystemBackend};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let result = if args.is_empty() {
        launch()
    } else if args.len() == 1 && matches!(args[0].as_str(), "--help" | "-h" | "help") {
        print_help();
        Ok(())
    } else {
        run_command(&args.join(" "))
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("clock: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run_command(line: &str) -> Result<(), String> {
    let command = parse_command(line).map_err(|error| error.to_string())?;
    let mut app = system_app().map_err(|error| error.to_string())?;
    let response = execute(&mut app, command, daily_core::time::system_now())?;
    for line in response.lines {
        println!("{line}");
    }
    Ok(())
}

fn execute(
    app: &mut Daily<SystemBackend>,
    command: Command,
    now: ClockNow,
) -> Result<Response, String> {
    if matches!(&command, Command::Help) {
        return Ok(Response {
            lines: help_lines(),
            editor: None,
        });
    }
    if matches!(&command, Command::Tick) {
        return Ok(Response {
            lines: app.tick_clock(now).map_err(|error| error.to_string())?,
            editor: None,
        });
    }
    let allowed = matches!(
        &command,
        Command::TimerStart { .. }
            | Command::TimerPause(_)
            | Command::TimerResume(_)
            | Command::TimerCancel(_)
            | Command::StopwatchStart
            | Command::StopwatchPause
            | Command::StopwatchReset
            | Command::AlarmAdd { .. }
            | Command::AlarmRepeat { .. }
            | Command::AlarmCancel(_)
            | Command::WorldAdd(_)
            | Command::WorldRemove(_)
            | Command::WorldList
            | Command::Tick
            | Command::Status
    );
    if !allowed {
        return Err("this command belongs to another Daily app; type --help".into());
    }
    app.execute(command, "", now)
        .map_err(|error| error.to_string())
}

fn help_lines() -> Vec<String> {
    [
        "timer start <duration> [label] | timer pomodoro|focus [label] | timer pause|resume|cancel <id>",
        "stopwatch start|pause|reset",
        "alarm add <YYYY-MM-DDTHH:MM[:SS]|@unix-ms> [label] | alarm repeat <HH:MM> <Mon,Wed,Fri> <IANA-zone> [label] | alarm cancel <id>",
        "world list | world add|remove <IANA-zone>",
        "status | tick",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

fn print_help() {
    for line in help_lines() {
        println!("{line}");
    }
    println!(
        "Alarms and timers are handed to Windows for the next 30 days, so they ring with Clock closed.\n\
         Windows drops them if the PC is off at that time. Offline only; no autostart or telemetry."
    );
}

#[cfg(windows)]
fn launch() -> Result<(), String> {
    windows::run()
}

#[cfg(not(windows))]
fn launch() -> Result<(), String> {
    print_help();
    println!(
        "The Clock window is Windows-only; commands and fake-backed tests work on this platform."
    );
    Ok(())
}
