//! desktop-agent serve [--port 8765] [--config PATH] [--settings PATH]
//! desktop-agent check "press ctrl+t"                 show what the safety gate says

use desktop_agent::{check_lines, control, indicator, session, Brain, EchoSettings, PlannerConfig};
use std::path::PathBuf;
use std::process::ExitCode;

fn option<'a>(args: &'a [String], flag: &str) -> Result<Option<&'a str>, String> {
    match args.iter().position(|arg| arg == flag) {
        Some(index) => args
            .get(index + 1)
            .map(|value| Some(value.as_str()))
            .ok_or_else(|| format!("{flag} needs a value")),
        None => Ok(None),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("serve") => {
            let port = match option(&args, "--port") {
                Ok(Some(value)) => match value.parse::<u16>() {
                    Ok(port) => port,
                    Err(_) => {
                        eprintln!("--port must be a valid TCP port");
                        return ExitCode::FAILURE;
                    }
                },
                Ok(None) => 8765,
                Err(error) => {
                    eprintln!("{error}");
                    return ExitCode::FAILURE;
                }
            };
            let config_path = match option(&args, "--config") {
                Ok(value) => value.map(PathBuf::from),
                Err(error) => {
                    eprintln!("{error}");
                    return ExitCode::FAILURE;
                }
            };
            let settings_path = match option(&args, "--settings") {
                Ok(value) => value.map(PathBuf::from),
                Err(error) => {
                    eprintln!("{error}");
                    return ExitCode::FAILURE;
                }
            };
            let config = match PlannerConfig::load(config_path.as_deref()) {
                Ok(config) => config,
                Err(error) => {
                    eprintln!("{error}");
                    return ExitCode::FAILURE;
                }
            };
            let planner = match config.build() {
                Ok(planner) => planner,
                Err(error) => {
                    eprintln!("{error}");
                    return ExitCode::FAILURE;
                }
            };
            let settings = match EchoSettings::load(settings_path.as_deref()) {
                Ok(settings) => settings,
                Err(error) => {
                    eprintln!("{error}");
                    return ExitCode::FAILURE;
                }
            };
            let indicator_config = match indicator::load_config(settings_path.as_deref()) {
                Ok(config) => config,
                Err(error) => {
                    eprintln!("{error}");
                    return ExitCode::FAILURE;
                }
            };
            if port == 0 {
                eprintln!("--port must be greater than zero");
                return ExitCode::FAILURE;
            }
            let session_listener = match session::bind(port) {
                Ok(listener) => listener,
                Err(error) => {
                    eprintln!("{error}");
                    return ExitCode::FAILURE;
                }
            };
            let session_config = config.clone();
            let session_handle = session::SessionHandle::new();
            let indicator_events = match session_handle.subscribe() {
                Ok(events) => events,
                Err(error) => {
                    eprintln!("{error}");
                    return ExitCode::FAILURE;
                }
            };
            let indicator = indicator::start(indicator_events, indicator_config);
            let control_handle = session_handle.clone();
            std::thread::spawn(move || {
                if let Err(error) = session::serve_with_handle(
                    session_listener,
                    session_config,
                    settings,
                    session_handle,
                ) {
                    eprintln!("Echo session listener stopped: {error}");
                }
            });
            let Some(path) = control::endpoint_path(port) else {
                eprintln!("could not find your user folder");
                return ExitCode::FAILURE;
            };
            let token = control::new_token();
            let exit = match control::bind(&path, &token) {
                Ok((l, _endpoint)) => {
                    println!(
                        "Desktop Agent brain ready ({}); Echo session ws://127.0.0.1:{}/v1/session. Ctrl+C to stop.",
                        path.display(),
                        port
                    );
                    control::serve(l, token, Brain::with_session(planner, control_handle));
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            };
            drop(indicator);
            exit
        }
        Some("check") => {
            for c in check_lines(&args[1..].join("\n")) {
                println!("{:9} {}  {}", c.verdict, c.line, c.reason);
            }
            ExitCode::SUCCESS
        }
        _ => {
            println!(
                "desktop-agent serve [--port 8765] [--config PATH] [--settings PATH]\ndesktop-agent check \"press ctrl+t\""
            );
            ExitCode::SUCCESS
        }
    }
}
