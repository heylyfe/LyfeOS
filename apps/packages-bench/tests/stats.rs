use packages_bench::model::{Approach, Sample};
use packages_bench::stats::{median, percentile, summarize};
use std::fs;
use std::path::PathBuf;

fn samples() -> Vec<Sample> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/samples.json");
    serde_json::from_str(&fs::read_to_string(path).expect("samples fixture should be readable"))
        .expect("samples fixture should deserialize")
}

#[test]
fn computes_warm_statistics_without_hiding_failures() {
    let samples = samples();
    let cli: Vec<Sample> = samples
        .iter()
        .filter(|sample| sample.approach == Approach::Cli)
        .cloned()
        .collect();
    let warm: Vec<Sample> = cli
        .iter()
        .filter(|sample| sample.phase == packages_bench::model::Phase::Warm)
        .cloned()
        .collect();
    let stats = summarize(&warm);
    assert_eq!(stats.samples, 7);
    assert_eq!(stats.successes, 6);
    assert_eq!(stats.failures, 1);
    assert_eq!(stats.median_ms, Some(117.5));
    assert_eq!(stats.p95_ms, Some(130.0));
    assert_eq!(stats.parse_median_ms, Some(5.0));
    assert_eq!(stats.parse_p95_ms, Some(7.0));
    assert!((stats.mean_ms.unwrap() - 116.6666667).abs() < 0.0001);

    let all = summarize(&samples);
    assert_eq!(all.unsupported, 1);
    assert_eq!(all.failures, 1);
}

#[test]
fn percentile_handles_empty_even_and_non_finite_inputs() {
    assert_eq!(median(&[]), None);
    assert_eq!(median(&[4.0, 1.0, 3.0, 2.0]), Some(2.5));
    assert_eq!(percentile(&[1.0, 2.0, 3.0, 4.0], 0.95), Some(4.0));
    assert_eq!(percentile(&[1.0, 2.0], 0.0), Some(1.0));
    assert_eq!(percentile(&[f64::NAN, 2.0], 0.95), Some(2.0));
    assert_eq!(percentile(&[1.0], 1.1), None);
}
