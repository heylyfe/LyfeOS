use packages_bench::decision::decide;
use packages_bench::model::{Approach, BenchmarkReport, Operation, Sample, SampleStatus};
use packages_bench::probe::{preflight_source, run_probe, validate_rest_url, Config};
use packages_bench::report::{config_summary, group_report, json, render_table, successful_hash};
use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn main() {
    match run() {
        Ok(true) => {}
        Ok(false) => std::process::exit(2),
        Err(error) => {
            eprintln!("packages-bench: {error}");
            std::process::exit(2);
        }
    }
}

fn run() -> Result<bool, String> {
    let Some(config) = parse_args(std::env::args_os().skip(1))? else {
        print_help();
        return Ok(true);
    };
    if !cfg!(windows) {
        return Err(
            "live probes require Windows; Linux is for fixture tests and compile-checks only"
                .to_owned(),
        );
    }
    validate_config(&config)?;
    let mut config = config;
    if config.approaches.iter().any(|approach| {
        matches!(
            approach,
            Approach::Cli | Approach::Com | Approach::PowerShell
        )
    }) {
        config.source_agreement_preflight = preflight_source(&config);
    } else {
        config.source_agreement_preflight = "not required for direct-only probes".to_owned();
    }
    if config.source_agreement_preflight.starts_with("blocked:")
        && config.assume_source_agreements_accepted
    {
        return Err("source preflight is blocked; refusing structured source reads".to_owned());
    }
    let mut samples = Vec::new();
    for operation in Operation::ALL {
        for run in 0..config.runs {
            let order: Vec<Approach> = if run % 2 == 0 {
                config.approaches.clone()
            } else {
                config.approaches.iter().rev().copied().collect()
            };
            for approach in order {
                samples.push(run_probe(&config, approach, operation, run));
            }
        }
    }
    let mut groups = Vec::new();
    for approach in &config.approaches {
        for operation in Operation::ALL {
            let group_samples: Vec<Sample> = samples
                .iter()
                .filter(|sample| sample.approach == *approach && sample.operation == operation)
                .cloned()
                .collect();
            let cli_samples: Vec<Sample> = samples
                .iter()
                .filter(|sample| sample.approach == Approach::Cli && sample.operation == operation)
                .cloned()
                .collect();
            let cli_hash = successful_hash(&cli_samples);
            groups.push(group_report(
                *approach,
                operation,
                group_samples,
                cli_hash.as_deref(),
            ));
        }
    }
    let decisions = decide(&groups, config.approve_index_direct);
    let report = BenchmarkReport {
        schema_version: 1,
        mode: "windows-read-only-probes".to_owned(),
        generated_at_unix: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
        config: config_summary(&config),
        groups,
        decisions,
    };
    let table = render_table(&report);
    print!("{table}");
    let serialized = json(&report).map_err(|error| format!("cannot serialize report: {error}"))?;
    fs::write(&config.output, format!("{serialized}\n"))
        .map_err(|error| format!("cannot write {}: {error}", config.output.display()))?;
    println!("JSON written to {}", config.output.display());
    Ok(!samples
        .iter()
        .any(|sample| sample.status == SampleStatus::Failed))
}

fn parse_args(arguments: impl Iterator<Item = OsString>) -> Result<Option<Config>, String> {
    let mut config = Config::default();
    let mut arguments = arguments;
    while let Some(argument) = arguments.next() {
        let flag = argument
            .to_str()
            .ok_or_else(|| "arguments must be valid UTF-8".to_owned())?;
        match flag {
            "-h" | "--help" => return Ok(None),
            "--runs" => config.runs = parse_number(&mut arguments, flag)?,
            "--timeout-secs" => {
                config.timeout = Duration::from_secs(parse_number(&mut arguments, flag)?)
            }
            "--max-output-bytes" => config.max_output_bytes = parse_number(&mut arguments, flag)?,
            "--query" => config.query = parse_string(&mut arguments, flag)?,
            "--id" => config.package_id = parse_string(&mut arguments, flag)?,
            "--source" => config.source = parse_string(&mut arguments, flag)?,
            "--output" => config.output = PathBuf::from(parse_os(&mut arguments, flag)?),
            "--approaches" => {
                let value = parse_string(&mut arguments, flag)?;
                config.approaches = value
                    .split(',')
                    .map(|value| {
                        Approach::parse(value.trim()).ok_or_else(|| {
                            format!("unknown approach {value:?}; expected cli,com,powershell,rest,index")
                        })
                    })
                    .collect::<Result<Vec<_>, _>>()?;
            }
            "--winget" => config.winget = parse_os(&mut arguments, flag)?,
            "--powershell" => config.powershell = parse_os(&mut arguments, flag)?,
            "--curl" => config.curl = parse_os(&mut arguments, flag)?,
            "--sqlite3" => config.sqlite3 = parse_os(&mut arguments, flag)?,
            "--rest-base-url" => config.rest_base_url = Some(parse_string(&mut arguments, flag)?),
            "--rest-api-version" => config.rest_api_version = parse_string(&mut arguments, flag)?,
            "--index-path" => {
                config.index_path = Some(PathBuf::from(parse_os(&mut arguments, flag)?))
            }
            "--index-sql-dir" => {
                config.index_sql_dir = Some(PathBuf::from(parse_os(&mut arguments, flag)?))
            }
            "--com-probe" => {
                config.com_probe = Some(PathBuf::from(parse_os(&mut arguments, flag)?))
            }
            "--assume-source-agreements-accepted" => {
                config.assume_source_agreements_accepted = true;
            }
            "--approve-index-direct" => config.approve_index_direct = true,
            _ => return Err(format!("unknown argument {flag:?}; use --help")),
        }
    }
    Ok(Some(config))
}

fn parse_os(
    arguments: &mut impl Iterator<Item = OsString>,
    flag: &str,
) -> Result<OsString, String> {
    arguments
        .next()
        .ok_or_else(|| format!("{flag} requires a value"))
}

fn parse_string(
    arguments: &mut impl Iterator<Item = OsString>,
    flag: &str,
) -> Result<String, String> {
    parse_os(arguments, flag)?
        .into_string()
        .map_err(|_| format!("{flag} requires valid UTF-8"))
}

fn parse_number<T: std::str::FromStr>(
    arguments: &mut impl Iterator<Item = OsString>,
    flag: &str,
) -> Result<T, String> {
    parse_string(arguments, flag)?
        .parse()
        .map_err(|_| format!("{flag} requires a numeric value"))
}

fn validate_config(config: &Config) -> Result<(), String> {
    if !(2..=25).contains(&config.runs) {
        return Err(
            "--runs must be between 2 and 25; use 7 or more for the decision rule".to_owned(),
        );
    }
    if config.approaches.is_empty() {
        return Err("--approaches must not be empty".to_owned());
    }
    if config.timeout.as_secs() == 0 || config.timeout.as_secs() > 3600 {
        return Err("--timeout-secs must be between 1 and 3600".to_owned());
    }
    if !(64 * 1024..=64 * 1024 * 1024).contains(&config.max_output_bytes) {
        return Err("--max-output-bytes must be between 65536 and 67108864".to_owned());
    }
    for (name, value) in [
        ("query", &config.query),
        ("id", &config.package_id),
        ("source", &config.source),
    ] {
        if value.is_empty() || value.chars().any(|character| character.is_control()) {
            return Err(format!(
                "--{name} must be non-empty and contain no control characters"
            ));
        }
    }
    if let Some(url) = &config.rest_base_url {
        validate_rest_url(url)?;
    }
    if config.approve_index_direct && config.index_path.is_none() {
        return Err("--approve-index-direct requires --index-path".to_owned());
    }
    Ok(())
}

fn print_help() {
    println!(
        "packages-bench — read-only WinGet approach benchmark\n\n\
         Usage: cargo run --release --manifest-path apps/packages-bench/Cargo.toml -- [OPTIONS]\n\n\
         --runs N                         Repetitions per approach/operation (2..25; default 7)\n\
         --query TEXT                     Search query (default Microsoft.PowerShell)\n\
         --id ID                          Exact package ID for show (default Microsoft.PowerShell)\n\
         --source NAME                    WinGet source (default winget)\n\
         --approaches LIST                cli,com,powershell,rest,index (default all)\n\
         --output PATH                    JSON report path (default packages-bench-results.json)\n\
         --timeout-secs N                 Per-probe safety timeout (default 120)\n\
         --max-output-bytes N             Capture limit per stdout/stderr stream\n\
         --rest-base-url URL              Owner-approved Microsoft.Rest base URL\n\
         --rest-api-version VERSION       REST schema version (default 1.4.0)\n\
         --index-path PATH                Read-only SQLite index copy\n\
         --index-sql-dir PATH             Directory containing search.sql and show.sql\n\
         --com-probe PATH                 External COM JSON probe instead of the PowerShell host\n\
         --assume-source-agreements-accepted\n\
                                         Attest that agreements are already accepted; no acceptance flag is passed\n\
         --approve-index-direct           Attest schema, freshness, trust, and fallback review\n\
         --winget PATH --powershell PATH --curl PATH --sqlite3 PATH\n\
                                         Override probe executables\n\n\
         Live probes are Windows-only and sequential. Install/uninstall rows are help/options-only proxies."
    );
}
