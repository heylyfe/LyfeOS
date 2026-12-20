use packages_bench::decision::decide;
use packages_bench::model::{Approach, BenchmarkReport, Operation, Phase, Sample, SampleStatus};
use packages_bench::probe::Config;
use packages_bench::report::{config_summary, group_report, json, render_table};

#[test]
fn table_and_json_include_stats_decisions_and_timing_definition() {
    let config = Config {
        runs: 6,
        approaches: vec![Approach::Cli],
        query: "fixture-query".to_owned(),
        package_id: "Fixture.Package".to_owned(),
        source_agreement_preflight: "fixture preflight".to_owned(),
        ..Config::default()
    };
    let samples: Vec<Sample> = (0..6)
        .map(|run| Sample {
            approach: Approach::Cli,
            operation: Operation::Search,
            run,
            phase: if run == 0 { Phase::Cold } else { Phase::Warm },
            status: SampleStatus::Success,
            elapsed_ms: Some(100.0 + run as f64),
            parse_ms: Some(2.0),
            exit_code: Some(0),
            bytes: 100,
            rows: 1,
            result_hash: Some("0123456789abcdef".to_owned()),
            proxy: false,
            detail: Some("fixture-detail".to_owned()),
            error: None,
        })
        .collect();
    let groups = vec![group_report(
        Approach::Cli,
        Operation::Search,
        samples,
        None,
    )];
    let report = BenchmarkReport {
        schema_version: 1,
        mode: "fixture-report".to_owned(),
        generated_at_unix: 0,
        config: config_summary(&config),
        decisions: decide(&groups, false),
        groups,
    };
    let table = render_table(&report);
    assert!(table.contains("Packages read-only approach benchmark"));
    assert!(table.contains("not a reboot"));
    assert!(table.contains("decision search"));
    let serialized = json(&report).expect("report should serialize");
    let value: serde_json::Value =
        serde_json::from_str(&serialized).expect("report JSON should parse");
    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["groups"][0]["samples"].as_array().unwrap().len(), 6);
    assert!(value["config"]["phase_definition"]
        .as_str()
        .unwrap()
        .contains("persistent COM/runspace"));
    assert!(!serialized.contains("raw probe output"));
    assert!(!serialized.contains("Microsoft PowerShell"));
}
