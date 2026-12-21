//! desktop-agent serve [--port 8765] [--config PATH]  start Echo's control port
//! desktop-agent check "press ctrl+t"                 show what the safety gate says

use desktop_agent::{check_lines, control, Brain, PlannerConfig};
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
            let planner = match PlannerConfig::load(config_path.as_deref())
                .and_then(|config| config.build())
            {
                Ok(planner) => planner,
                Err(error) => {
                    eprintln!("{error}");
                    return ExitCode::FAILURE;
                }
            };
            let Some(path) = control::endpoint_path(port) else {
                eprintln!("could not find your user folder");
                return ExitCode::FAILURE;
            };
            let token = control::new_token();
            match control::bind(&path, &token) {
                Ok((l, _endpoint)) => {
                    println!(
                        "Desktop Agent brain ready ({}). Ctrl+C to stop.",
                        path.display()
                    );
                    control::serve(l, token, Brain::new(planner));
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            }
        }
        Some("check") => {
            for c in check_lines(&args[1..].join("\n")) {
                println!("{:9} {}  {}", c.verdict, c.line, c.reason);
            }
            ExitCode::SUCCESS
        }
        _ => {
            println!(
                "desktop-agent serve [--port 8765] [--config PATH]\ndesktop-agent check \"press ctrl+t\""
            );
            ExitCode::SUCCESS
        }
    }
}
