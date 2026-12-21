use std::fs;
use std::net::{IpAddr, Ipv4Addr};
use std::time::Duration;

use network_diagnostics::{
    GamingHealthSnapshot, GamingHealthState, HealthHistoryFile, HistoryError, ProbeTarget,
    HEALTH_HISTORY_MAX_AGE_SECS,
};
use tempfile::tempdir;

fn snapshot(target: &str, state: Option<GamingHealthState>, sequence: u64) -> GamingHealthSnapshot {
    GamingHealthSnapshot {
        sequence,
        observed_at: Duration::from_secs(123),
        target: ProbeTarget::hostname(target),
        resolved_target: Some(IpAddr::V4(Ipv4Addr::new(192, 0, 2, 55))),
        state,
        reason: format!("synthetic {state:?} reason"),
        fresh: true,
        samples: 10,
        replies: 10,
        timeouts: 0,
        errors: 0,
        mean_rtt: Some(Duration::from_millis(20)),
        p95_rtt: Some(Duration::from_millis(22)),
        jitter: Some(Duration::from_millis(2)),
        timeout_ratio: Some(0.0),
        error_ratio: Some(0.0),
        last_outcome: None,
        last_error: Some("sensitive synthetic error".to_string()),
    }
}

fn good(target: &str, sequence: u64) -> GamingHealthSnapshot {
    snapshot(target, Some(GamingHealthState::Good), sequence)
}

fn bad(target: &str, sequence: u64) -> GamingHealthSnapshot {
    snapshot(target, Some(GamingHealthState::Bad), sequence)
}

#[test]
fn history_is_opt_in_round_trips_and_summarizes_without_probe_fields() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("history.jsonl");
    let mut history = HealthHistoryFile::open_at(&path, 1_000).unwrap();
    assert!(history.is_empty());
    assert!(!path.exists());

    history.append(&good("target-a", 1), 1_000).unwrap();
    history.append(&bad("target-a", 2), 1_002).unwrap();

    assert_eq!(history.len(), 2);
    assert!(path.exists());
    let text = fs::read_to_string(&path).unwrap();
    assert_eq!(text.lines().count(), 2);
    assert!(!text.contains("sensitive synthetic error"));
    assert!(!text.contains("resolved_target"));
    assert!(!text.contains("observed_at"));

    let loaded = HealthHistoryFile::open_at(&path, 1_002).unwrap();
    let summary = loaded.summarize(1_001, None);
    assert_eq!(summary.state, Some(GamingHealthState::Bad));
    assert_eq!(summary.target.as_deref(), Some("target-a"));
    assert_eq!(summary.snapshot_count, 2);
    assert_eq!(summary.good_count, 1);
    assert_eq!(summary.bad_count, 1);
    assert_eq!(summary.nearest_distance_seconds, Some(1));
    assert!(summary.explanation.starts_with("Yes:"));
}

#[test]
fn retention_uses_seven_day_boundary_and_compacts_corrupt_lines() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("history.jsonl");
    let mut history = HealthHistoryFile::open_at(&path, 1_000).unwrap();
    history.append(&good("target-a", 1), 1_000).unwrap();
    history
        .append(&bad("target-a", 2), 1_000 + HEALTH_HISTORY_MAX_AGE_SECS)
        .unwrap();
    assert_eq!(history.len(), 2);
    history
        .append(&good("target-a", 3), 1_001 + HEALTH_HISTORY_MAX_AGE_SECS)
        .unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(
        history
            .entries()
            .map(|entry| entry.sequence)
            .collect::<Vec<_>>(),
        vec![2, 3]
    );

    let now = 1_001 + HEALTH_HISTORY_MAX_AGE_SECS;
    let loaded = HealthHistoryFile::open_at(&path, now).unwrap();
    assert_eq!(loaded.len(), 2);
    assert_eq!(loaded.summarize(1_000, None).state, None);

    fs::write(
        &path,
        format!("{}\n{{not json\n", fs::read_to_string(&path).unwrap()),
    )
    .unwrap();
    let mut loaded = HealthHistoryFile::open_at(&path, now).unwrap();
    assert_eq!(loaded.skipped_lines(), 1);
    assert_eq!(loaded.summarize(now, None).skipped_lines, 1);
    let report = loaded.append(&good("target-a", 4), now + 2).unwrap();
    assert!(report.compacted);
    assert_eq!(report.skipped_lines, 1);

    let reopened = HealthHistoryFile::open_at(&path, now + 2).unwrap();
    assert_eq!(reopened.skipped_lines(), 0);
    assert_eq!(
        reopened
            .entries()
            .map(|entry| entry.sequence)
            .collect::<Vec<_>>(),
        vec![2, 3, 4]
    );
    for line in fs::read_to_string(&path).unwrap().lines() {
        serde_json::from_str::<network_diagnostics::HealthHistoryEntry>(line).unwrap();
    }
}

#[test]
fn summaries_isolate_targets_and_report_coverage_gaps() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("history.jsonl");
    let mut history = HealthHistoryFile::open_at(&path, 1_400).unwrap();
    history.append(&good("target-a", 1), 1_000).unwrap();
    history.append(&bad("target-b", 2), 1_001).unwrap();
    history
        .append(
            &snapshot("target-a", Some(GamingHealthState::Unstable), 3),
            1_100,
        )
        .unwrap();
    history
        .append(&snapshot("target-a", None, 4), 1_400)
        .unwrap();

    let summary = history.summarize(1_000, None);
    assert_eq!(summary.target.as_deref(), Some("target-a"));
    assert_eq!(summary.state, Some(GamingHealthState::Unstable));
    assert_eq!(summary.good_count, 1);
    assert_eq!(summary.unstable_count, 1);
    assert_eq!(summary.bad_count, 0);
    assert_eq!(summary.snapshot_count, 2);

    let other = history.summarize(1_000, Some("target-b"));
    assert_eq!(other.state, Some(GamingHealthState::Bad));
    assert_eq!(other.snapshot_count, 1);

    let unknown = history.summarize(1_600, None);
    assert_eq!(unknown.state, None);
    assert_eq!(unknown.unknown_count, 1);
    assert_eq!(unknown.snapshot_count, 1);
    assert!(unknown.nearest.is_some());
    assert!(unknown.explanation.contains("cannot say"));

    let gap = history.summarize(10_000, None);
    assert_eq!(gap.state, None);
    assert_eq!(gap.snapshot_count, 0);
    assert!(gap.nearest.is_none());
    assert!(gap.target.is_none());
    assert!(gap.explanation.contains("not continuous"));

    let boundary = history.summarize(1_300, None);
    assert_eq!(boundary.good_count, 1);
    let outside = history.summarize(1_301, None);
    assert_eq!(outside.good_count, 0);
}

#[test]
fn invalid_paths_entries_and_regressing_timestamps_are_rejected() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("history.jsonl");
    let mut history = HealthHistoryFile::open_at(&path, 1_000).unwrap();
    history.append(&good("target-a", 1), 1_000).unwrap();

    assert!(matches!(
        history.append(&good("target-a", 2), 999),
        Err(HistoryError::NonMonotonicTimestamp)
    ));
    assert!(matches!(
        history.append(&good(&"x".repeat(513), 2), 1_001),
        Err(HistoryError::InvalidEntry(_))
    ));
    assert!(matches!(
        history.append(&good("bad\nname", 2), 1_001),
        Err(HistoryError::InvalidEntry(_))
    ));
    let mut invalid_ratio = good("target-a", 2);
    invalid_ratio.timeout_ratio = Some(f64::NAN);
    assert!(matches!(
        history.append(&invalid_ratio, 1_001),
        Err(HistoryError::InvalidEntry(_))
    ));
    assert_eq!(history.len(), 1);
    assert!(matches!(
        HealthHistoryFile::open_at("relative-history.jsonl", 1_000),
        Err(HistoryError::InvalidPath(_))
    ));

    let future_path = directory.path().join("future.jsonl");
    let mut future = HealthHistoryFile::open_at(&future_path, 2_000).unwrap();
    future.append(&good("target-a", 1), 2_000).unwrap();
    let loaded = HealthHistoryFile::open_at(&future_path, 1_000).unwrap();
    assert!(loaded.is_empty());
    assert_eq!(loaded.skipped_lines(), 1);
}

#[test]
fn append_io_failure_reloads_before_a_successful_retry() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("missing-parent/history.jsonl");
    let mut history = HealthHistoryFile::open_at(&path, 1_000).unwrap();
    assert!(matches!(
        history.append(&good("target-a", 1), 1_000),
        Err(HistoryError::Io { .. })
    ));
    assert!(history.is_empty());

    fs::create_dir(path.parent().unwrap()).unwrap();
    history.append(&good("target-a", 2), 1_001).unwrap();
    let reopened = HealthHistoryFile::open_at(&path, 1_001).unwrap();
    assert_eq!(
        reopened
            .entries()
            .map(|entry| entry.sequence)
            .collect::<Vec<_>>(),
        vec![2]
    );
}

#[test]
fn missing_history_query_does_not_create_a_file() {
    let directory = tempdir().unwrap();
    let path = directory.path().join("missing.jsonl");
    let history = HealthHistoryFile::open_at(&path, 1_000).unwrap();
    let summary = history.summarize(1_000, None);
    assert_eq!(summary.state, None);
    assert_eq!(summary.snapshot_count, 0);
    assert!(!path.exists());
}
