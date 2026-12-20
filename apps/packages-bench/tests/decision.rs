use packages_bench::decision::decide;
use packages_bench::model::{Approach, Operation, Phase, Sample, SampleStatus};
use packages_bench::report::group_report;

fn sample(
    approach: Approach,
    operation: Operation,
    run: usize,
    elapsed: f64,
    hash: &str,
) -> Sample {
    Sample {
        approach,
        operation,
        run,
        phase: if run == 0 { Phase::Cold } else { Phase::Warm },
        status: SampleStatus::Success,
        elapsed_ms: Some(elapsed),
        parse_ms: Some(1.0),
        exit_code: Some(0),
        bytes: 100,
        rows: 1,
        result_hash: Some(hash.to_owned()),
        proxy: false,
        detail: None,
        error: None,
    }
}

fn group(
    approach: Approach,
    operation: Operation,
    elapsed: f64,
    hash: &str,
    cli_hash: &str,
) -> packages_bench::model::GroupReport {
    let samples = (0..6)
        .map(|run| sample(approach, operation, run, elapsed, hash))
        .collect();
    group_report(approach, operation, samples, Some(cli_hash))
}

fn search_groups(
    cli_ms: f64,
    com_ms: f64,
    index_ms: f64,
) -> Vec<packages_bench::model::GroupReport> {
    vec![
        group(Approach::Cli, Operation::Search, cli_ms, "same", "same"),
        group(Approach::Com, Operation::Search, com_ms, "same", "same"),
        group(Approach::Index, Operation::Search, index_ms, "same", "same"),
    ]
}

#[test]
fn requires_a_meaningful_gain_before_replacing_cli() {
    let decisions = decide(&search_groups(1000.0, 950.0, 900.0), false);
    let search = decisions
        .iter()
        .find(|decision| decision.operation == Operation::Search)
        .unwrap();
    assert_eq!(search.selected, Some(Approach::Cli));
}

#[test]
fn selects_com_only_with_parity_and_cold_start_within_budget() {
    let decisions = decide(&search_groups(1000.0, 700.0, 900.0), false);
    let search = decisions
        .iter()
        .find(|decision| decision.operation == Operation::Search)
        .unwrap();
    assert_eq!(search.selected, Some(Approach::Com));

    let mut groups = search_groups(1000.0, 700.0, 900.0);
    groups[1].samples[0].elapsed_ms = Some(2000.0);
    groups[1].cold = packages_bench::stats::summarize(&groups[1].samples[0..1]);
    let decisions = decide(&groups, false);
    let search = decisions
        .iter()
        .find(|decision| decision.operation == Operation::Search)
        .unwrap();
    assert_eq!(search.selected, Some(Approach::Cli));
}

#[test]
fn index_requires_explicit_approval() {
    let groups = search_groups(1000.0, 1000.0, 500.0);
    let blocked = decide(&groups, false);
    let search = blocked
        .iter()
        .find(|decision| decision.operation == Operation::Search)
        .unwrap();
    assert_eq!(search.selected, Some(Approach::Cli));
    assert!(search
        .reasons
        .iter()
        .any(|reason| reason.contains("approval")));

    let approved = decide(&groups, true);
    let search = approved
        .iter()
        .find(|decision| decision.operation == Operation::Search)
        .unwrap();
    assert_eq!(search.selected, Some(Approach::Index));
}

#[test]
fn rejects_parity_mismatch_and_fast_failures() {
    let mut groups = search_groups(1000.0, 700.0, 900.0);
    groups[1].parity_with_cli = Some(false);
    let decisions = decide(&groups, false);
    let search = decisions
        .iter()
        .find(|decision| decision.operation == Operation::Search)
        .unwrap();
    assert_eq!(search.selected, Some(Approach::Cli));

    let mut groups = search_groups(1000.0, 700.0, 900.0);
    groups[1].samples[1].status = SampleStatus::Failed;
    groups[1].samples[1].elapsed_ms = Some(1.0);
    groups[1].all = packages_bench::stats::summarize(&groups[1].samples);
    groups[1].warm = packages_bench::stats::summarize(&groups[1].samples[1..]);
    let decisions = decide(&groups, false);
    let search = decisions
        .iter()
        .find(|decision| decision.operation == Operation::Search)
        .unwrap();
    assert_eq!(search.selected, Some(Approach::Cli));
}
