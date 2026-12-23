#[cfg(windows)]
mod page;
#[cfg(windows)]
mod windows;

use daily_core::calculator_session::{CalculatorSession, SessionMode};
use daily_core::programmer::Base;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let result = if args.is_empty() {
        launch(false)
    } else if args == ["page"] {
        launch(true)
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
    let mut degrees = true;
    let (mode, base, expression) = match args.first().map(String::as_str) {
        Some("sci" | "scientific" | "--scientific") => {
            degrees = args.get(1).map(String::as_str) != Some("--radians");
            let start = if degrees { 1 } else { 2 };
            (SessionMode::Scientific, Base::Hex, args[start..].join(" "))
        }
        Some("prog" | "programmer" | "--programmer") => {
            let mut base = Base::Hex;
            let mut start = 1;
            if args.get(1).map(String::as_str) == Some("--base") {
                let name = args.get(2).ok_or("--base requires hex, dec, oct, or bin")?;
                base = Base::parse(name).ok_or("--base requires hex, dec, oct, or bin")?;
                start = 3;
            }
            (SessionMode::Programmer, base, args[start..].join(" "))
        }
        Some("calc") => (SessionMode::Standard, Base::Hex, args[1..].join(" ")),
        _ => (SessionMode::Standard, Base::Hex, args.join(" ")),
    };
    if expression.trim().is_empty() {
        return Err("enter an expression or --help".into());
    }
    let mut session = CalculatorSession::default();
    session.set_mode(mode);
    session.set_degrees(degrees);
    session.set_base(base);
    session
        .push(&expression)
        .map_err(|error| error.to_string())?;
    println!("{}", session.evaluate().map_err(|error| error.to_string())?);
    Ok(())
}

fn print_help() {
    println!("calculator [calc|sci [--radians]] <expression>");
    println!("calculator page: opens the sums page");
    println!("calculator prog [--base hex|dec|oct|bin] <expression>");
    println!("calculator convert <category> <value> <from> <to>");
    println!("Standard: digits, decimal, + - * / % and parentheses.");
    println!("Scientific: sqrt(), sin(), cos(), tan(), ln(), exp(), pi, e and ^; degrees unless --radians.");
    println!("Programmer: unsigned u64, 0x/0b/0o literals, & | ^ ~ << >> and checked arithmetic.");
    println!("Conversions: length, mass, temperature, time, data, speed and volume.");
    println!("200 + 10% is 220; 10% alone is 0.1. Offline only; no telemetry or currency rates.");
}

#[cfg(windows)]
fn launch(page: bool) -> Result<(), String> {
    if page {
        return match page::open(true)? {
            true => design_tokens::ui::win32::message_loop(),
            false => Ok(()),
        };
    }
    windows::run()
}

#[cfg(not(windows))]
fn launch(_page: bool) -> Result<(), String> {
    print_help();
    println!("The keypad window is Windows-only; the headless evaluator works on this platform.");
    Ok(())
}
