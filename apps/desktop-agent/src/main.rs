//! desktop-agent serve [--port 8765]   start the brain on Echo's control port
//! desktop-agent check "press ctrl+t"  show what the safety gate says

use desktop_agent::{check_lines, control, Brain, LinesPlanner};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("serve") => {
            let port = args
                .iter()
                .position(|a| a == "--port")
                .and_then(|i| args.get(i + 1))
                .and_then(|p| p.parse().ok())
                .unwrap_or(8765);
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
                    control::serve(l, token, Brain::new(Box::new(LinesPlanner)));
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
            println!("desktop-agent serve [--port 8765]\ndesktop-agent check \"press ctrl+t\"");
            ExitCode::SUCCESS
        }
    }
}
