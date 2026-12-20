use crate::model::{
    Approach, BenchmarkReport, ConfigSummary, GroupReport, Operation, Sample, SampleStatus, Stats,
};
use crate::probe::Config;
use crate::stats::summarize;
use std::fmt::Write as _;

pub fn config_summary(config: &Config) -> ConfigSummary {
    ConfigSummary {
        runs: config.runs,
        query: config.query.clone(),
        package_id: config.package_id.clone(),
        source: config.source.clone(),
        timeout_seconds: config.timeout.as_secs(),
        max_output_bytes: config.max_output_bytes,
        approaches: config.approaches.clone(),
        rest_configured: config.rest_base_url.is_some(),
        index_configured: config.index_path.is_some(),
        index_approved: config.approve_index_direct,
        assume_source_agreements_accepted: config.assume_source_agreements_accepted,
        sequential: true,
        phase_definition: "cold=first measured process per operation/approach in this invocation; warm=later processes with OS/source caches warm; not a reboot or persistent COM/runspace measurement".to_owned(),
        source_agreement_preflight: config.source_agreement_preflight.clone(),
    }
}

pub fn group_report(
    approach: Approach,
    operation: Operation,
    samples: Vec<Sample>,
    cli_hash: Option<&str>,
) -> GroupReport {
    let cold: Vec<Sample> = samples
        .iter()
        .filter(|sample| sample.phase == crate::model::Phase::Cold)
        .cloned()
        .collect();
    let warm: Vec<Sample> = samples
        .iter()
        .filter(|sample| sample.phase == crate::model::Phase::Warm)
        .cloned()
        .collect();
    let parity_with_cli = if approach == Approach::Cli {
        None
    } else {
        match (cli_hash, successful_hash(&samples)) {
            (Some(cli), Some(candidate)) => Some(cli == candidate),
            _ => None,
        }
    };
    let note = samples.iter().find_map(|sample| sample.detail.clone());
    GroupReport {
        approach,
        operation,
        cold: summarize(&cold),
        warm: summarize(&warm),
        all: summarize(&samples),
        parity_with_cli,
        note,
        samples,
    }
}

pub fn successful_hash(samples: &[Sample]) -> Option<String> {
    let mut hashes = samples
        .iter()
        .filter(|sample| sample.status == SampleStatus::Success)
        .filter_map(|sample| sample.result_hash.as_ref());
    let first = hashes.next()?.clone();
    if hashes.all(|hash| hash == &first) {
        Some(first)
    } else {
        None
    }
}

pub fn render_table(report: &BenchmarkReport) -> String {
    let mut output = String::new();
    let _ = writeln!(
        output,
        "Packages read-only approach benchmark (sequential; times in ms)"
    );
    let _ = writeln!(
        output,
        "mode={} runs={} source={} preflight={}",
        report.mode,
        report.config.runs,
        report.config.source,
        report.config.source_agreement_preflight
    );
    let _ = writeln!(output, "phase: {}", report.config.phase_definition);
    let _ = writeln!(output, "{}", "-".repeat(150));
    let _ = writeln!(
        output,
        "{:<11} {:<17} {:>12} {:>12} {:>12} {:>12} {:>9} {:>10} {:>8} note",
        "approach",
        "operation",
        "cold med/p95",
        "warm med/p95",
        "warm mean",
        "parse p95",
        "ok/runs",
        "rows",
        "hash"
    );
    let _ = writeln!(output, "{}", "-".repeat(150));
    for group in &report.groups {
        let _ = writeln!(
            output,
            "{:<11} {:<17} {:>12} {:>12} {:>12} {:>12} {:>9} {:>10} {:>8} {}",
            group.approach.as_str(),
            group.operation.as_str(),
            pair(group.cold.median_ms, group.cold.p95_ms),
            pair(group.warm.median_ms, group.warm.p95_ms),
            number(group.warm.mean_ms),
            number(group.warm.parse_p95_ms),
            format!("{}/{}", group.all.successes, group.all.samples),
            group.all.rows,
            group
                .samples
                .iter()
                .find_map(|sample| sample.result_hash.as_ref())
                .map(|hash| &hash[..8])
                .unwrap_or("-"),
            group.note.as_deref().unwrap_or("-"),
        );
    }
    let _ = writeln!(output, "{}", "-".repeat(150));
    for decision in &report.decisions {
        let _ = writeln!(
            output,
            "decision {:<17}: {} — {}",
            decision.operation.as_str(),
            decision
                .selected
                .map(|approach| approach.as_str())
                .unwrap_or("none"),
            decision.reasons.join("; ")
        );
    }
    output
}

fn pair(median: Option<f64>, p95: Option<f64>) -> String {
    format!("{}/{}", number(median), number(p95))
}

fn number(value: Option<f64>) -> String {
    value
        .map(|value| format!("{value:.1}"))
        .unwrap_or_else(|| "-".to_owned())
}

pub fn stats_for(samples: &[Sample]) -> Stats {
    summarize(samples)
}

pub fn json(report: &BenchmarkReport) -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(report)
}
