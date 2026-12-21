#[cfg(windows)]
mod windows;

use daily_core::calculator::Mode;
use daily_core::calculator_session::CalculatorSession;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let result = if args.is_empty() {
        launch()
    } else {
        evaluate_cli(&args)
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("calculator: {error}");
            ExitCode::FAILURE
        }
    }
}

fn evaluate_cli(args: &[String]) -> Result<(), String> {
    if args.len() == 1 && matches!(args[0].as_str(), "--help" | "-h" | "help") {
        print_help();
        return Ok(());
    }
    let (mode, expression) = match args.first().map(String::as_str) {
        Some("sci" | "scientific" | "--scientific") => (Mode::Scientific, args[1..].join(" ")),
        Some("calc") => (Mode::Standard, args[1..].join(" ")),
        _ => (Mode::Standard, args.join(" ")),
    };
    if expression.trim().is_empty() {
        return Err("enter an expression or --help".into());
    }
    let mut session = CalculatorSession::default();
    session.set_mode(mode);
    session
        .push(&expression)
        .map_err(|error| error.to_string())?;
    println!("{}", session.evaluate().map_err(|error| error.to_string())?);
    Ok(())
}

fn print_help() {
    println!("calculator [calc|sci] <expression>");
    println!("calculator convert <category> <value> <from> <to>");
    println!("Standard: digits, decimal, + - * / % and parentheses.");
    println!("Scientific: sqrt(), sin(), cos(), tan(), ln(), exp(), pi, e and ^; radians.");
    println!("Conversions: length, mass, temperature, time, data, speed and volume.");
    println!("Percent is postfix division by 100. Offline only; no telemetry or currency rates.");
}

#[cfg(windows)]
fn launch() -> Result<(), String> {
    windows::run()
}

#[cfg(not(windows))]
fn launch() -> Result<(), String> {
    print_help();
    println!("The keypad window is Windows-only; the headless evaluator works on this platform.");
    Ok(())
}
