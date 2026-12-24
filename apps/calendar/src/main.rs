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
    } else if args == ["flyout"] {
        flyout()
    } else {
        run_command(&args.join(" "))
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("calendar: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Anything that is not a command is an event to add: `dentist Tuesday 3pm`.
fn interpret(line: &str) -> Result<Command, String> {
    let line = line.trim();
    let mut words = line.split_whitespace();
    let first = words.next().unwrap_or_default().to_ascii_lowercase();
    let second = words.next().unwrap_or_default();
    let is_command = match first.as_str() {
        "" => true,
        "help" | "tick" => second.is_empty(),
        "event" => ["", "add", "new", "repeat", "reminder", "delete"].contains(&second),
        "calendar" => ["", "today", "week", "month", "import", "export"].contains(&second),
        _ => false,
    };
    if is_command {
        return parse_command(line).map_err(|error| error.to_string());
    }
    Ok(Command::EventNew {
        text: line.to_owned(),
    })
}

fn run_command(line: &str) -> Result<(), String> {
    let command = interpret(line)?;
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
        let timezone = daily_core::time::system_zone()
            .unwrap_or_else(|_| "UTC".parse().expect("UTC is a valid IANA zone"));
        return Ok(Response {
            lines: app
                .tick_calendar(now, timezone)
                .map_err(|error| error.to_string())?,
            editor: None,
        });
    }
    let allowed = matches!(
        &command,
        Command::CalendarToday
            | Command::CalendarWeek(_)
            | Command::CalendarMonth(_, _)
            | Command::CalendarImport(_)
            | Command::CalendarExport(_)
            | Command::EventAdd { .. }
            | Command::EventNew { .. }
            | Command::EventRepeat { .. }
            | Command::EventReminder { .. }
            | Command::EventDelete { .. }
    );
    if !allowed {
        return Err("this command belongs to another Daily app; type --help".into());
    }
    app.execute(command, "", now)
        .map_err(|error| error.to_string())
}

fn help_lines() -> Vec<String> {
    [
        "calendar today | calendar week <YYYY-MM-DD> | calendar month <YYYY-MM>",
        "dentist Tuesday 3pm | Mum's birthday 3 May every year (no time means all day)",
        "event add <start> <end> <IANA-zone> <summary>",
        "event repeat <uid> <DAILY|WEEKLY|MONTHLY|YEARLY> <interval>",
        "event reminder <uid> <minutes; 0 disables> | event delete <uid>",
        "calendar import <path.ics> | calendar export <path.ics>",
        "tick",
        "flyout (the small calendar beside the taskbar clock)",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

fn print_help() {
    for line in help_lines() {
        println!("{line}");
    }
    println!("Events are plain ICS files. Reminders in the next 30 days are handed to Windows, so they show with Calendar closed. No cloud or telemetry.");
}

#[cfg(windows)]
fn launch() -> Result<(), String> {
    windows::run()
}

#[cfg(not(windows))]
fn launch() -> Result<(), String> {
    print_help();
    println!("The Calendar window is Windows-only; commands and fake-backed tests work on this platform.");
    Ok(())
}

#[cfg(windows)]
fn flyout() -> Result<(), String> {
    windows::flyout()
}

#[cfg(not(windows))]
fn flyout() -> Result<(), String> {
    Err("the small calendar is Windows-only".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_may_start_with_the_name_of_a_command() {
        for line in [
            "event planning Friday",
            "Help Sam move Friday",
            "dentist 3pm",
        ] {
            assert!(
                matches!(interpret(line), Ok(Command::EventNew { text }) if text == line),
                "{line}"
            );
        }
        assert!(matches!(
            interpret("calendar today"),
            Ok(Command::CalendarToday)
        ));
        assert!(matches!(interpret("help"), Ok(Command::Help)));
        assert!(interpret("event add nonsense").is_err());
    }
}
