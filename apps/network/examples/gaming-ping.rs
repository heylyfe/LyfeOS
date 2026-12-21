use std::env;
use std::net::IpAddr;
use std::path::PathBuf;
use std::time::Duration;

use network_diagnostics::{
    unix_time_seconds, FakeClock, FakePingProbe, GamingHealthSnapshot, GamingHealthState,
    GamingPingConfig, GamingPingMonitor, HealthHistoryFile, HealthHistorySummary, ProbeOutcome,
    ProbeTarget, PublicDnsProvider,
};

const USAGE: &str = concat!(
    "usage:\n",
    "  gaming-ping --fake good|unstable|bad [--history ABSOLUTE_FILE]\n",
    "  gaming-ping --live --target IPV4_OR_HOSTNAME [--count 1..150] [--history ABSOLUTE_FILE]\n",
    "  gaming-ping --live --gateway ADAPTER_ID [--count 1..150] [--history ABSOLUTE_FILE]\n",
    "  gaming-ping --live --public-dns cloudflare|google|quad9 [--count 1..150] [--history ABSOLUTE_FILE]\n",
    "  gaming-ping --history ABSOLUTE_FILE --at UNIX_SECONDS [--target EXACT_TARGET]"
);

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}\n{USAGE}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), String> {
    let arguments = env::args().skip(1).collect::<Vec<_>>();
    if arguments
        .first()
        .is_some_and(|argument| argument == "--history")
    {
        return run_history_query(&arguments);
    }
    if arguments
        .first()
        .is_some_and(|argument| argument == "--fake")
    {
        let scenario = arguments
            .get(1)
            .ok_or_else(|| "--fake requires a scenario".to_string())?;
        let history = parse_fake_history(&arguments[2..])?;
        return run_fake(scenario, history);
    }
    if arguments
        .first()
        .is_some_and(|argument| argument == "--live")
    {
        let (target, count, history) = parse_live_target(&arguments[1..])?;
        return run_live(target, count, history);
    }
    Err("expected an explicit fake scenario, live target, or history query".to_string())
}

fn run_fake(scenario: &str, history_path: Option<PathBuf>) -> Result<(), String> {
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
    let mut history = open_history(history_path)?;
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
        let current = monitor.poll().map_err(|error| error.to_string())?;
        if let Some(current) = current {
            record_snapshot(&mut history, &current)?;
            snapshot = Some(current);
        }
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

fn parse_fake_history(arguments: &[String]) -> Result<Option<PathBuf>, String> {
    let mut history = None;
    let mut index = 0;
    while index < arguments.len() {
        match arguments[index].as_str() {
            "--history" => {
                let value = required_value(arguments, index, "--history")?;
                set_history(&mut history, value)?;
                index += 2;
            }
            option => return Err(format!("unknown fake option {option}")),
        }
    }
    Ok(history)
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

fn parse_live_target(
    arguments: &[String],
) -> Result<(ProbeTarget, usize, Option<PathBuf>), String> {
    let mut target = None;
    let mut count = 10_usize;
    let mut history = None;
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
            "--history" => {
                let value = required_value(arguments, index, "--history")?;
                set_history(&mut history, value)?;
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
    Ok((target, count, history))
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

fn set_history(history: &mut Option<PathBuf>, value: &str) -> Result<(), String> {
    if history.is_some() {
        return Err("history may be specified only once".to_string());
    }
    if value.is_empty() {
        return Err("--history requires a non-empty absolute path".to_string());
    }
    *history = Some(PathBuf::from(value));
    Ok(())
}

#[cfg(windows)]
fn run_live(
    target: ProbeTarget,
    count: usize,
    history_path: Option<PathBuf>,
) -> Result<(), String> {
    use network_diagnostics::{MonotonicClock, WindowsPingProbe};

    let mut history = open_history(history_path)?;
    println!("mode=live; only the explicitly selected target will be probed");
    println!("selected_target={target}");
    let mut monitor = GamingPingMonitor::new(
        GamingPingConfig::default(),
        target,
        WindowsPingProbe,
        MonotonicClock::default(),
    )
    .map_err(|error| error.to_string())?;
    run_polls(&mut monitor, count, &mut history)
}

#[cfg(not(windows))]
fn run_live(
    _target: ProbeTarget,
    _count: usize,
    _history_path: Option<PathBuf>,
) -> Result<(), String> {
    Err("the live gaming probe backend is available only on Windows; use --fake for synthetic tests".to_string())
}

#[cfg(windows)]
fn run_polls(
    monitor: &mut GamingPingMonitor,
    count: usize,
    history: &mut Option<HealthHistoryFile>,
) -> Result<(), String> {
    let mut completed = 0;
    while completed < count {
        if let Some(snapshot) = monitor.poll().map_err(|error| error.to_string())? {
            completed += 1;
            print_snapshot(&snapshot);
            record_snapshot(history, &snapshot)?;
        } else {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    Ok(())
}

fn open_history(path: Option<PathBuf>) -> Result<Option<HealthHistoryFile>, String> {
    path.map(|path| HealthHistoryFile::open(path).map_err(|error| error.to_string()))
        .transpose()
}

fn record_snapshot(
    history: &mut Option<HealthHistoryFile>,
    snapshot: &GamingHealthSnapshot,
) -> Result<(), String> {
    let Some(history) = history.as_mut() else {
        return Ok(());
    };
    let recorded_at = unix_time_seconds().map_err(|error| error.to_string())?;
    let report = history
        .append(snapshot, recorded_at)
        .map_err(|error| error.to_string())?;
    println!(
        "history_recorded_at={recorded_at} history_entries={} history_compacted={} history_skipped_lines={}",
        report.retained_entries, report.compacted, report.skipped_lines
    );
    Ok(())
}

fn run_history_query(arguments: &[String]) -> Result<(), String> {
    let path = PathBuf::from(required_value(arguments, 0, "--history")?);
    let mut queried_at = None;
    let mut target = None;
    let mut index = 2;
    while index < arguments.len() {
        match arguments[index].as_str() {
            "--at" => {
                if queried_at.is_some() {
                    return Err("--at may be specified only once".to_string());
                }
                let value = required_value(arguments, index, "--at")?;
                queried_at = Some(
                    value
                        .parse::<u64>()
                        .map_err(|error| format!("invalid Unix timestamp: {error}"))?,
                );
                index += 2;
            }
            "--target" => {
                if target.is_some() {
                    return Err(
                        "--target may be specified only once in a history query".to_string()
                    );
                }
                let value = required_value(arguments, index, "--target")?;
                if value.is_empty() {
                    return Err("history --target requires a non-empty exact target".to_string());
                }
                target = Some(value.to_string());
                index += 2;
            }
            option => return Err(format!("unknown history query option {option}")),
        }
    }
    let queried_at =
        queried_at.ok_or_else(|| "history query requires --at UNIX_SECONDS".to_string())?;
    let history = HealthHistoryFile::open(path).map_err(|error| error.to_string())?;
    let summary = history.summarize(queried_at, target.as_deref());
    print_history_summary(&summary);
    Ok(())
}

fn print_history_summary(summary: &HealthHistorySummary) {
    println!("mode=history; no probes or Windows network APIs were used");
    println!("query_time={}", summary.queried_at_unix_seconds);
    println!(
        "result={}",
        summary
            .state
            .map(|state| state.to_string())
            .unwrap_or_else(|| "unknown".to_string())
    );
    println!("explanation={}", summary.explanation);
    println!("target={}", summary.target.as_deref().unwrap_or("unknown"));
    println!(
        "window_snapshots={} good={} unstable={} bad={} unknown={}",
        summary.snapshot_count,
        summary.good_count,
        summary.unstable_count,
        summary.bad_count,
        summary.unknown_count
    );
    if let Some(nearest) = &summary.nearest {
        println!(
            "nearest_recorded_at={} nearest_distance_seconds={} nearest_state={} nearest_reason={}",
            nearest.recorded_at_unix_seconds,
            summary
                .nearest_distance_seconds
                .map(|distance| distance.to_string())
                .unwrap_or_else(|| "unknown".to_string()),
            nearest
                .state
                .map(|state| state.to_string())
                .unwrap_or_else(|| "unknown".to_string()),
            nearest.reason
        );
    } else {
        println!(
            "nearest_recorded_at=unknown nearest_distance_seconds=unknown nearest_state=unknown"
        );
    }
    println!("skipped_lines={}", summary.skipped_lines);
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
    println!("explanation={}", snapshot.explanation());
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
