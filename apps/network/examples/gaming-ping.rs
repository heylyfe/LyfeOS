use std::env;
use std::net::IpAddr;
use std::time::Duration;

use network_diagnostics::{
    FakeClock, FakePingProbe, GamingHealthSnapshot, GamingHealthState, GamingPingConfig,
    GamingPingMonitor, ProbeOutcome, ProbeTarget, PublicDnsProvider,
};

const USAGE: &str = "usage:\n  gaming-ping --fake good|unstable|bad\n  gaming-ping --live --target IPV4_OR_HOSTNAME [--count 1..150]\n  gaming-ping --live --gateway ADAPTER_ID [--count 1..150]\n  gaming-ping --live --public-dns cloudflare|google|quad9 [--count 1..150]";

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}\n{USAGE}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), String> {
    let arguments = env::args().skip(1).collect::<Vec<_>>();
    if arguments.len() == 2 && arguments[0] == "--fake" {
        return run_fake(&arguments[1]);
    }
    if arguments
        .first()
        .is_some_and(|argument| argument == "--live")
    {
        let (target, count) = parse_live_target(&arguments[1..])?;
        return run_live(target, count);
    }
    Err("expected an explicit fake scenario or live target".to_string())
}

fn run_fake(scenario: &str) -> Result<(), String> {
    let (outcomes, expected) = match scenario {
        "good" => (alternating_replies(20, 22), GamingHealthState::Good),
        "unstable" => (alternating_replies(20, 60), GamingHealthState::Unstable),
        "bad" => {
            let mut outcomes = vec![ProbeOutcome::Reply(Duration::from_millis(20)); 9];
            outcomes.push(ProbeOutcome::Timeout);
            (outcomes, GamingHealthState::Bad)
        }
        _ => return Err(format!("unknown fake scenario {scenario}")),
    };
    let probe = FakePingProbe::new(outcomes);
    let clock = FakeClock::default();
    let mut monitor = GamingPingMonitor::new(
        GamingPingConfig::default(),
        ProbeTarget::Ip("192.0.2.10".parse().map_err(|error| format!("{error}"))?),
        probe,
        clock.clone(),
    )
    .map_err(|error| error.to_string())?;
    println!("mode=synthetic; no Windows APIs or network queries were used");
    let mut snapshot = None;
    for index in 0..10 {
        if index != 0 {
            clock.advance(Duration::from_secs(2));
        }
        snapshot = monitor.poll().map_err(|error| error.to_string())?;
    }
    let snapshot = snapshot.ok_or_else(|| "fake monitor did not poll".to_string())?;
    print_snapshot(&snapshot);
    if snapshot.state != Some(expected) {
        return Err(format!(
            "fake scenario {scenario} produced {:?}, expected {expected}",
            snapshot.state
        ));
    }
    Ok(())
}

fn alternating_replies(first: u64, second: u64) -> Vec<ProbeOutcome> {
    (0..10)
        .map(|index| {
            ProbeOutcome::Reply(Duration::from_millis(if index % 2 == 0 {
                first
            } else {
                second
            }))
        })
        .collect()
}

fn parse_live_target(arguments: &[String]) -> Result<(ProbeTarget, usize), String> {
    let mut target = None;
    let mut count = 10_usize;
    let mut index = 0;
    while index < arguments.len() {
        match arguments[index].as_str() {
            "--target" => {
                let value = required_value(arguments, index, "--target")?;
                set_target(
                    &mut target,
                    value
                        .parse::<IpAddr>()
                        .map(ProbeTarget::Ip)
                        .unwrap_or_else(|_| ProbeTarget::hostname(value)),
                )?;
                index += 2;
            }
            "--gateway" => {
                let value = required_value(arguments, index, "--gateway")?;
                set_target(&mut target, ProbeTarget::gateway(value))?;
                index += 2;
            }
            "--public-dns" => {
                let value = required_value(arguments, index, "--public-dns")?;
                let provider = match value.to_ascii_lowercase().as_str() {
                    "cloudflare" => PublicDnsProvider::Cloudflare,
                    "google" => PublicDnsProvider::Google,
                    "quad9" => PublicDnsProvider::Quad9,
                    _ => return Err(format!("unknown public DNS provider {value}")),
                };
                set_target(&mut target, ProbeTarget::public_dns(provider))?;
                index += 2;
            }
            "--count" => {
                let value = required_value(arguments, index, "--count")?;
                count = value
                    .parse::<usize>()
                    .ok()
                    .filter(|count| (1..=150).contains(count))
                    .ok_or_else(|| "--count must be between 1 and 150".to_string())?;
                index += 2;
            }
            option => return Err(format!("unknown live option {option}")),
        }
    }
    let target = target.ok_or_else(|| "live mode requires exactly one target".to_string())?;
    target.validate().map_err(|error| error.to_string())?;
    Ok((target, count))
}

fn required_value<'a>(
    arguments: &'a [String],
    index: usize,
    option: &str,
) -> Result<&'a str, String> {
    arguments
        .get(index + 1)
        .map(String::as_str)
        .ok_or_else(|| format!("{option} requires a value"))
}

fn set_target(target: &mut Option<ProbeTarget>, value: ProbeTarget) -> Result<(), String> {
    if target.is_some() {
        return Err("live mode accepts exactly one target option".to_string());
    }
    *target = Some(value);
    Ok(())
}

#[cfg(windows)]
fn run_live(target: ProbeTarget, count: usize) -> Result<(), String> {
    use network_diagnostics::{MonotonicClock, WindowsPingProbe};

    println!("mode=live; only the explicitly selected target will be probed");
    println!("selected_target={target}");
    let mut monitor = GamingPingMonitor::new(
        GamingPingConfig::default(),
        target,
        WindowsPingProbe,
        MonotonicClock::default(),
    )
    .map_err(|error| error.to_string())?;
    run_polls(&mut monitor, count)
}

#[cfg(not(windows))]
fn run_live(_target: ProbeTarget, _count: usize) -> Result<(), String> {
    Err("the live gaming probe backend is available only on Windows; use --fake for synthetic tests".to_string())
}

#[cfg(windows)]
fn run_polls(monitor: &mut GamingPingMonitor, count: usize) -> Result<(), String> {
    let mut completed = 0;
    while completed < count {
        if let Some(snapshot) = monitor.poll().map_err(|error| error.to_string())? {
            completed += 1;
            print_snapshot(&snapshot);
        } else {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    Ok(())
}

fn print_snapshot(snapshot: &GamingHealthSnapshot) {
    println!(
        "sequence={} observed_at={:.3}s state={} fresh={} samples={} replies={} timeouts={} errors={}",
        snapshot.sequence,
        snapshot.observed_at.as_secs_f64(),
        snapshot
            .state
            .map(|state| state.to_string())
            .unwrap_or_else(|| "unknown".to_string()),
        snapshot.fresh,
        snapshot.samples,
        snapshot.replies,
        snapshot.timeouts,
        snapshot.errors
    );
    println!(
        "target={} resolved_target={} mean_rtt={} jitter={} p95_rtt={} timeout_ratio={} error_ratio={}",
        snapshot.target,
        snapshot
            .resolved_target
            .map(|address| address.to_string())
            .unwrap_or_else(|| "unknown".to_string()),
        optional_duration(snapshot.mean_rtt),
        optional_duration(snapshot.jitter),
        optional_duration(snapshot.p95_rtt),
        optional_ratio(snapshot.timeout_ratio),
        optional_ratio(snapshot.error_ratio)
    );
    println!("reason={}", snapshot.reason);
    if let Some(error) = &snapshot.last_error {
        println!("last_error={error}");
    }
}

fn optional_duration(value: Option<Duration>) -> String {
    value.map_or_else(
        || "unknown".to_string(),
        |duration| format!("{:.1}ms", duration.as_secs_f64() * 1000.0),
    )
}

fn optional_ratio(value: Option<f64>) -> String {
    value.map_or_else(
        || "unknown".to_string(),
        |ratio| format!("{:.2}%", ratio * 100.0),
    )
}
