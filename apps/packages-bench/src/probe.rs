use crate::model::{Approach, Operation, Phase, Sample, SampleStatus};
use crate::parse::parse_output;
use serde_json::json;
use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct Config {
    pub runs: usize,
    pub query: String,
    pub package_id: String,
    pub source: String,
    pub output: PathBuf,
    pub timeout: Duration,
    pub max_output_bytes: usize,
    pub approaches: Vec<Approach>,
    pub winget: OsString,
    pub powershell: OsString,
    pub curl: OsString,
    pub sqlite3: OsString,
    pub rest_base_url: Option<String>,
    pub rest_api_version: String,
    pub index_path: Option<PathBuf>,
    pub index_sql_dir: Option<PathBuf>,
    pub com_probe: Option<PathBuf>,
    pub assume_source_agreements_accepted: bool,
    pub approve_index_direct: bool,
    pub source_agreement_preflight: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            runs: 7,
            query: "Microsoft.PowerShell".to_owned(),
            package_id: "Microsoft.PowerShell".to_owned(),
            source: "winget".to_owned(),
            output: PathBuf::from("packages-bench-results.json"),
            timeout: Duration::from_secs(120),
            max_output_bytes: 8 * 1024 * 1024,
            approaches: Approach::ALL.to_vec(),
            winget: OsString::from("winget"),
            powershell: OsString::from("powershell.exe"),
            curl: OsString::from("curl.exe"),
            sqlite3: OsString::from("sqlite3.exe"),
            rest_base_url: None,
            rest_api_version: "1.4.0".to_owned(),
            index_path: None,
            index_sql_dir: None,
            com_probe: None,
            assume_source_agreements_accepted: false,
            approve_index_direct: false,
            source_agreement_preflight: "not run".to_owned(),
        }
    }
}

#[derive(Debug)]
struct CommandSpec {
    program: OsString,
    args: Vec<OsString>,
    env: Vec<(OsString, OsString)>,
    detail: Option<String>,
}

#[derive(Debug)]
struct CommandOutput {
    status: Option<ExitStatus>,
    stdout: String,
    stderr: String,
    bytes: u64,
    timed_out: bool,
    truncated: bool,
}

#[derive(Debug)]
struct Captured {
    text: String,
    bytes: u64,
    truncated: bool,
}

pub fn run_probe(config: &Config, approach: Approach, operation: Operation, run: usize) -> Sample {
    let phase = if run == 0 { Phase::Cold } else { Phase::Warm };
    let spec = match command_spec(config, approach, operation) {
        Ok(spec) => spec,
        Err(reason) => {
            return Sample::skipped(approach, operation, run, phase, reason);
        }
    };
    let Some(spec) = spec else {
        return Sample::unsupported(
            approach,
            operation,
            run,
            phase,
            "this approach cannot perform the operation authoritatively on its own".to_owned(),
        );
    };
    let started = Instant::now();
    let output = match run_command(&spec, config.timeout, config.max_output_bytes) {
        Ok(output) => output,
        Err(kind) => {
            return failed_sample(
                approach,
                operation,
                run,
                started.elapsed(),
                None,
                0,
                format!("spawn failed: {kind:?}"),
            );
        }
    };
    let elapsed = started.elapsed();
    let bytes = output.bytes;
    if output.timed_out {
        return failed_sample(
            approach,
            operation,
            run,
            elapsed,
            output.status.and_then(exit_code),
            bytes,
            format!(
                "read-only probe exceeded {} seconds",
                config.timeout.as_secs()
            ),
        );
    }
    if output.truncated {
        return failed_sample(
            approach,
            operation,
            run,
            elapsed,
            output.status.and_then(exit_code),
            bytes,
            "probe output exceeded the configured capture limit".to_owned(),
        );
    }
    let code = output.status.and_then(exit_code);
    if !output.status.is_some_and(|status| status.success()) {
        return failed_sample(
            approach,
            operation,
            run,
            elapsed,
            code,
            bytes,
            format!(
                "read-only probe exited unsuccessfully{}",
                code.map(|code| format!(" with code {code}"))
                    .unwrap_or_default()
            ),
        );
    }
    let parse_started = Instant::now();
    match parse_output(approach, operation, &output.stdout) {
        Ok(parsed) => Sample {
            approach,
            operation,
            run,
            phase,
            status: SampleStatus::Success,
            elapsed_ms: Some(duration_ms(elapsed)),
            parse_ms: Some(duration_ms(parse_started.elapsed())),
            exit_code: code,
            bytes,
            rows: parsed.rows.len() as u64,
            result_hash: Some(parsed.result_hash),
            proxy: parsed.proxy.is_some(),
            detail: merge_detail(parsed.detail, spec.detail),
            error: None,
        },
        Err(parse_error) => Sample {
            approach,
            operation,
            run,
            phase,
            status: SampleStatus::Failed,
            elapsed_ms: Some(duration_ms(elapsed)),
            parse_ms: Some(duration_ms(parse_started.elapsed())),
            exit_code: code,
            bytes,
            rows: 0,
            result_hash: None,
            proxy: operation.is_startup_proxy(),
            detail: spec.detail,
            error: Some(format!("parse failed: {parse_error}")),
        },
    }
}

fn merge_detail(primary: Option<String>, secondary: Option<String>) -> Option<String> {
    match (primary, secondary) {
        (Some(primary), Some(secondary)) if primary != secondary => {
            Some(format!("{primary}; {secondary}"))
        }
        (Some(primary), Some(_)) => Some(primary),
        (Some(primary), None) => Some(primary),
        (None, Some(secondary)) => Some(secondary),
        (None, None) => None,
    }
}

fn failed_sample(
    approach: Approach,
    operation: Operation,
    run: usize,
    elapsed: Duration,
    exit_code: Option<i32>,
    bytes: u64,
    error: String,
) -> Sample {
    let phase = if run == 0 { Phase::Cold } else { Phase::Warm };
    Sample {
        approach,
        operation,
        run,
        phase,
        status: SampleStatus::Failed,
        elapsed_ms: Some(duration_ms(elapsed)),
        parse_ms: None,
        exit_code,
        bytes,
        rows: 0,
        result_hash: None,
        proxy: operation.is_startup_proxy(),
        detail: None,
        error: Some(error),
    }
}

fn command_spec(
    config: &Config,
    approach: Approach,
    operation: Operation,
) -> Result<Option<CommandSpec>, String> {
    match approach {
        Approach::Cli => cli_spec(config, operation).map(Some),
        Approach::PowerShell => structured_spec(config, operation, false).map(Some),
        Approach::Com => structured_spec(config, operation, true).map(Some),
        Approach::Rest => rest_spec(config, operation),
        Approach::Index => index_spec(config, operation),
    }
}

fn cli_spec(config: &Config, operation: Operation) -> Result<CommandSpec, String> {
    let mut args = Vec::new();
    match operation {
        Operation::ListInstalled => {
            args.extend(strings(&[
                "list",
                "--source",
                &config.source,
                "--disable-interactivity",
            ]));
        }
        Operation::Search => {
            args.extend(strings(&[
                "search",
                "--query",
                &config.query,
                "--source",
                &config.source,
                "--count",
                "20",
                "--disable-interactivity",
            ]));
        }
        Operation::Show => {
            args.extend(strings(&[
                "show",
                "--id",
                &config.package_id,
                "--exact",
                "--source",
                &config.source,
                "--disable-interactivity",
            ]));
        }
        Operation::CheckUpdates => {
            args.extend(strings(&[
                "list",
                "--upgrade-available",
                "--source",
                &config.source,
                "--disable-interactivity",
            ]));
        }
        Operation::InstallStartup => {
            args.extend(strings(&["install", "--help", "--disable-interactivity"]));
        }
        Operation::UninstallStartup => {
            args.extend(strings(&["uninstall", "--help", "--disable-interactivity"]));
        }
    }
    Ok(CommandSpec {
        program: config.winget.clone(),
        args,
        env: Vec::new(),
        detail: operation
            .is_startup_proxy()
            .then(|| "help only; no installer executed".to_owned()),
    })
}

fn structured_spec(
    config: &Config,
    operation: Operation,
    com: bool,
) -> Result<CommandSpec, String> {
    if !operation.is_startup_proxy() && !config.assume_source_agreements_accepted {
        return Err("structured source reads are disabled until the owner confirms that source agreements are already accepted; see the runbook".to_owned());
    }
    if com {
        if let Some(probe) = &config.com_probe {
            return Ok(CommandSpec {
                program: probe.as_os_str().to_owned(),
                args: strings(&[
                    "--operation",
                    operation.as_str(),
                    "--query",
                    &config.query,
                    "--id",
                    &config.package_id,
                    "--source",
                    &config.source,
                ]),
                env: Vec::new(),
                detail: Some("external COM probe; no install/uninstall call".to_owned()),
            });
        }
    }
    let script = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("probes")
        .join(if com {
            "winget-com.ps1"
        } else {
            "winget-ps.ps1"
        });
    if !script.is_file() {
        return Err(format!("probe script is missing: {}", script.display()));
    }
    let mut args = strings(&["-NoLogo", "-NoProfile", "-NonInteractive", "-File"]);
    args.push(script.as_os_str().to_owned());
    args.extend(strings(&[
        "-Operation",
        operation.as_str(),
        "-Query",
        &config.query,
        "-PackageId",
        &config.package_id,
        "-Source",
        &config.source,
    ]));
    let env = vec![(
        OsString::from("PACKAGES_BENCH_ASSUME_SOURCE_AGREEMENTS_ACCEPTED"),
        OsString::from(if config.assume_source_agreements_accepted {
            "1"
        } else {
            "0"
        }),
    )];
    Ok(CommandSpec {
        program: config.powershell.clone(),
        args,
        env,
        detail: Some(if com {
            "COM through the module factory; host startup included".to_owned()
        } else {
            "PowerShell module; host startup included".to_owned()
        }),
    })
}

fn rest_spec(config: &Config, operation: Operation) -> Result<Option<CommandSpec>, String> {
    if matches!(
        operation,
        Operation::ListInstalled
            | Operation::CheckUpdates
            | Operation::InstallStartup
            | Operation::UninstallStartup
    ) {
        return Ok(None);
    }
    let base = config.rest_base_url.as_ref().ok_or_else(|| {
        "REST base URL not supplied; the default pre-indexed MSIX source is not a REST API"
            .to_owned()
    })?;
    validate_rest_url(base)?;
    let (endpoint, method, body) = match operation {
        Operation::Search => (
            "manifestSearch".to_owned(),
            "POST",
            Some(
                json!({
                    "MaximumResults": 20,
                    "FetchAllManifests": false,
                    "Query": { "KeyWord": config.query }
                })
                .to_string(),
            ),
        ),
        Operation::Show => (
            format!("packageManifests/{}", percent_encode(&config.package_id)),
            "GET",
            None,
        ),
        _ => return Ok(None),
    };
    let url = format!("{}/{}", base.trim_end_matches('/'), endpoint);
    let protocol = if base.to_ascii_lowercase().starts_with("http://") {
        "=http"
    } else {
        "=https"
    };
    let mut args = strings(&[
        "--fail",
        "--silent",
        "--show-error",
        "--proto",
        protocol,
        "--max-time",
        &config.timeout.as_secs().to_string(),
        "--connect-timeout",
        &config.timeout.as_secs().min(10).to_string(),
        "--max-filesize",
        &config.max_output_bytes.to_string(),
        "--header",
        "Accept: application/json",
        "--header",
        &format!("API-Version: {}", config.rest_api_version),
        "--header",
        "Windows-Package-Manager: packages-bench/0.1",
        "--request",
        method,
    ]);
    if let Some(body) = body {
        args.extend(strings(&[
            "--header",
            "Content-Type: application/json",
            "--data",
            &body,
        ]));
    }
    args.push(OsString::from(url));
    Ok(Some(CommandSpec {
        program: config.curl.clone(),
        args,
        env: Vec::new(),
        detail: Some("REST read endpoint; no authentication or writes".to_owned()),
    }))
}

fn index_spec(config: &Config, operation: Operation) -> Result<Option<CommandSpec>, String> {
    if !matches!(operation, Operation::Search | Operation::Show) {
        return Ok(None);
    }
    let path = config.index_path.as_ref().ok_or_else(|| {
        "index path not supplied; extract an owner-approved copy of the source index first"
            .to_owned()
    })?;
    if !path.is_file() {
        return Err(format!("index file is not readable: {}", path.display()));
    }
    let template = index_template(config, operation)?;
    validate_index_template(&template)?;
    let sql = template
        .replace("{{query}}", &sql_escape(&config.query))
        .replace("{{id}}", &sql_escape(&config.package_id))
        .replace("{{source}}", &sql_escape(&config.source))
        .replace("{{limit}}", "20");
    validate_read_only_sql(&sql)?;
    Ok(Some(CommandSpec {
        program: config.sqlite3.clone(),
        args: vec![
            OsString::from("-json"),
            OsString::from("-readonly"),
            path.as_os_str().to_owned(),
            OsString::from(sql),
        ],
        env: Vec::new(),
        detail: Some("sqlite3 process; schema-dependent read-only template".to_owned()),
    }))
}

fn index_template(config: &Config, operation: Operation) -> Result<String, String> {
    let name = match operation {
        Operation::Search => "search.sql",
        Operation::Show => "show.sql",
        _ => return Err("no index template for this operation".to_owned()),
    };
    if let Some(directory) = &config.index_sql_dir {
        let path = directory.join(name);
        return fs::read_to_string(&path).map_err(|error| {
            format!("cannot read index SQL template {}: {error}", path.display())
        });
    }
    match operation {
        Operation::Search => Ok(include_str!("../probes/index/search.sql").to_owned()),
        Operation::Show => Ok(include_str!("../probes/index/show.sql").to_owned()),
        _ => Err("no built-in index template".to_owned()),
    }
}

pub fn validate_index_template(template: &str) -> Result<(), String> {
    for placeholder in ["{{query}}", "{{id}}", "{{source}}"] {
        for (index, _) in template.match_indices(placeholder) {
            let before = index
                .checked_sub(1)
                .and_then(|position| template.as_bytes().get(position));
            let after = template.as_bytes().get(index + placeholder.len());
            if before != Some(&b'\'') || after != Some(&b'\'') {
                return Err(format!(
                    "{placeholder} must be inside a single-quoted SQL literal"
                ));
            }
        }
    }
    Ok(())
}

pub fn validate_read_only_sql(sql: &str) -> Result<(), String> {
    let trimmed = sql.trim();
    if trimmed.is_empty()
        || trimmed.contains("--")
        || trimmed.contains("/*")
        || trimmed.contains('\0')
    {
        return Err("SQL must be non-empty and contain no comments or NUL".to_owned());
    }
    let without_trailing = trimmed.strip_suffix(';').unwrap_or(trimmed).trim_end();
    if without_trailing.contains(';') {
        return Err("only one SQL statement is allowed".to_owned());
    }
    let first = without_trailing
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    if first != "SELECT" && first != "WITH" {
        return Err("index SQL must start with SELECT or WITH".to_owned());
    }
    let forbidden = [
        "INSERT",
        "UPDATE",
        "DELETE",
        "REPLACE",
        "CREATE",
        "ALTER",
        "DROP",
        "ATTACH",
        "DETACH",
        "PRAGMA",
        "VACUUM",
        "REINDEX",
        "LOAD_EXTENSION",
        "COMMIT",
        "ROLLBACK",
        "SAVEPOINT",
        "RELEASE",
        "GRANT",
        "REVOKE",
        "WRITEFILE",
        "SHELL",
        "SYSTEM",
    ];
    for token in without_trailing
        .split(|character: char| !character.is_ascii_alphanumeric() && character != '_')
        .filter(|token| !token.is_empty())
    {
        if forbidden.contains(&token.to_ascii_uppercase().as_str()) {
            return Err(format!("forbidden SQL token: {token}"));
        }
    }
    Ok(())
}

pub fn validate_rest_url(url: &str) -> Result<(), String> {
    let lower = url.to_ascii_lowercase();
    let https = lower.starts_with("https://");
    let loopback = lower.strip_prefix("http://").is_some_and(|remainder| {
        let authority = remainder.split('/').next().unwrap_or_default();
        authority == "localhost"
            || authority.starts_with("localhost:")
            || authority == "127.0.0.1"
            || authority.starts_with("127.0.0.1:")
            || authority == "[::1]"
            || authority.starts_with("[::1]:")
    });
    if !https && !loopback {
        return Err(
            "REST URL must use HTTPS (or explicit loopback HTTP for a local test source)"
                .to_owned(),
        );
    }
    let authority = url
        .split("://")
        .nth(1)
        .and_then(|remainder| remainder.split('/').next())
        .unwrap_or_default();
    if authority.is_empty()
        || url.contains('@')
        || url.contains('?')
        || url.contains('#')
        || url.contains('\\')
        || url.chars().any(char::is_whitespace)
    {
        return Err(
            "REST URL must not contain credentials, query strings, fragments, or newlines"
                .to_owned(),
        );
    }
    for marker in ["code=", "key=", "token=", "sig=", "secret="] {
        if lower.contains(marker) {
            return Err("REST URL appears to contain a credential".to_owned());
        }
    }
    Ok(())
}

pub fn preflight_source(config: &Config) -> String {
    let spec = CommandSpec {
        program: config.winget.clone(),
        args: strings(&[
            "source",
            "list",
            "--name",
            &config.source,
            "--disable-interactivity",
        ]),
        env: Vec::new(),
        detail: None,
    };
    match run_command(&spec, config.timeout, config.max_output_bytes) {
        Ok(output) if output.timed_out => "blocked: source preflight timed out".to_owned(),
        Ok(output) if output.truncated => {
            "blocked: source preflight output was truncated".to_owned()
        }
        Ok(output) if !output.status.is_some_and(|status| status.success()) => {
            "blocked: source preflight failed; do not run structured source reads".to_owned()
        }
        Ok(output) => {
            let lower = format!("{}\n{}", output.stdout, output.stderr).to_lowercase();
            if lower.contains("agreement") || lower.contains("accept") {
                "blocked: possible pending source agreement; owner review required".to_owned()
            } else {
                "no agreement warning observed; acceptance is an owner-attested assumption"
                    .to_owned()
            }
        }
        Err(kind) => format!("blocked: source preflight spawn failed: {kind:?}"),
    }
}

fn run_command(
    spec: &CommandSpec,
    timeout: Duration,
    max_output_bytes: usize,
) -> Result<CommandOutput, std::io::ErrorKind> {
    let mut command = Command::new(&spec.program);
    command
        .args(&spec.args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in &spec.env {
        command.env(key, value);
    }
    let mut child = command.spawn().map_err(|error| error.kind())?;
    let stdout = child.stdout.take().ok_or(std::io::ErrorKind::BrokenPipe)?;
    let stderr = child.stderr.take().ok_or(std::io::ErrorKind::BrokenPipe)?;
    let stdout_reader = thread::spawn(move || capture(stdout, max_output_bytes));
    let stderr_reader = thread::spawn(move || capture(stderr, max_output_bytes));
    let started = Instant::now();
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if started.elapsed() >= timeout => {
                timed_out = true;
                let _ = child.kill();
                break child.wait().ok();
            }
            Ok(None) => thread::sleep(Duration::from_millis(10)),
            Err(_) => {
                let _ = child.kill();
                break child.wait().ok();
            }
        }
    };
    let stdout = stdout_reader.join().unwrap_or_else(|_| Captured {
        text: String::new(),
        bytes: 0,
        truncated: true,
    });
    let stderr = stderr_reader.join().unwrap_or_else(|_| Captured {
        text: String::new(),
        bytes: 0,
        truncated: true,
    });
    Ok(CommandOutput {
        status,
        stdout: stdout.text,
        stderr: stderr.text,
        bytes: stdout.bytes.saturating_add(stderr.bytes),
        timed_out,
        truncated: stdout.truncated || stderr.truncated,
    })
}

fn capture(mut reader: impl Read, limit: usize) -> Captured {
    let mut captured = Vec::new();
    let mut buffer = [0_u8; 8192];
    let mut bytes = 0_u64;
    let mut truncated = false;
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => {
                bytes = bytes.saturating_add(count as u64);
                let remaining = limit.saturating_sub(captured.len());
                if remaining > 0 {
                    let take = remaining.min(count);
                    captured.extend_from_slice(&buffer[..take]);
                }
                if count > remaining {
                    truncated = true;
                }
            }
            Err(_) => {
                truncated = true;
                break;
            }
        }
    }
    Captured {
        text: String::from_utf8_lossy(&captured).into_owned(),
        bytes,
        truncated,
    }
}

fn exit_code(status: ExitStatus) -> Option<i32> {
    status.code()
}

fn duration_ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn strings(values: &[&str]) -> Vec<OsString> {
    values.iter().map(OsString::from).collect()
}

fn sql_escape(value: &str) -> String {
    value.replace('\'', "''")
}

fn percent_encode(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}
