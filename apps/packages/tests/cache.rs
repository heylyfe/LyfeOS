use packages::{
    CachePolicy, CacheStatus, CachedSource, CallControl, CancellationToken, ConsentApproval,
    ConsentDecision, ConsentPrompt, FakeReadFailure, FakeSource, Operation, OperationStatus,
    Package, PackageDetails, SourceAdapter, SourceError,
};
use std::time::Duration;

const ID: &str = "Contoso.Editor";

fn details() -> PackageDetails {
    let mut package = Package::new(
        ID.to_owned(),
        "Contoso Editor".to_owned(),
        "fake".to_owned(),
    );
    package.publisher = Some("Contoso Ltd.".to_owned());
    package.version = Some("2.4.1".to_owned());
    package.available_version = Some("2.4.1".to_owned());
    let mut details = PackageDetails::new(package);
    details.dependencies = vec!["Package: Contoso.Runtime".to_owned()];
    details.download_size_bytes = Some(1_024);
    details.installed_size_bytes = Some(2_048);
    details.requires_elevation = Some(false);
    details
}

fn fake() -> FakeSource {
    let mut source = FakeSource::new(vec![details()]);
    source.set_installed(ID, true);
    source
}

fn control(timeout: Duration) -> CallControl {
    CallControl::new(timeout, CancellationToken::new())
}

fn approval(operation: Operation) -> ConsentDecision {
    let prompt = match operation {
        Operation::Install => ConsentPrompt::for_install(&details()),
        Operation::Uninstall => ConsentPrompt::for_uninstall(&details()),
        Operation::Update => unreachable!("update prompts are built by update plans"),
    }
    .expect("consent prompt");
    ConsentDecision::Approved(ConsentApproval::new(prompt, true, true))
}

#[test]
fn fresh_hits_avoid_reads_and_offline_uses_labelled_stale_data() {
    let mut cached = CachedSource::new(fake(), CachePolicy::new(Duration::from_secs(60), 64));

    assert_eq!(cached.list().expect("initial list").len(), 1);
    assert_eq!(cached.last_read_status(), CacheStatus::Refreshed);
    assert_eq!(cached.inner().read_count("list"), 1);

    assert_eq!(cached.list().expect("fresh list").len(), 1);
    assert_eq!(cached.last_read_status(), CacheStatus::Fresh);
    assert_eq!(cached.inner().read_count("list"), 1);

    cached.set_policy(CachePolicy::new(Duration::ZERO, 64));
    cached.inner_mut().set_fail_reads(true);
    assert_eq!(cached.list().expect("stale fallback").len(), 1);
    assert_eq!(cached.last_read_status(), CacheStatus::StaleFallback);
    assert_eq!(cached.inner().read_count("list"), 2);
}

#[test]
fn cancellation_and_parse_errors_are_not_hidden_by_stale_data() {
    for failure in [FakeReadFailure::Cancelled, FakeReadFailure::Parse] {
        let mut cached = CachedSource::new(fake(), CachePolicy::new(Duration::ZERO, 64));
        cached.list().expect("initial list");
        cached.inner_mut().set_read_failure(Some(failure));

        let error = cached.list().expect_err("read failure");
        match failure {
            FakeReadFailure::Cancelled => {
                assert!(matches!(
                    error,
                    SourceError::Cancelled { operation: "list" }
                ));
            }
            FakeReadFailure::Parse => {
                assert!(matches!(error, SourceError::Parse(_)));
            }
            FakeReadFailure::Offline => unreachable!(),
        }
        assert_eq!(cached.last_read_status(), CacheStatus::Error);
    }
}

#[test]
fn refresh_skips_fresh_keys_and_reports_stale_failures() {
    let mut cached = CachedSource::new(fake(), CachePolicy::new(Duration::from_secs(60), 64));
    cached.list().expect("list");
    cached.search("Contoso").expect("search");
    cached.show(ID).expect("show");

    let report = cached
        .refresh_stale(&control(Duration::from_secs(60)))
        .expect("fresh refresh");
    assert_eq!(report.refreshed, 0);
    assert_eq!(report.already_fresh, 3);
    assert!(report.failures.is_empty());
    assert_eq!(cached.inner().read_count("list"), 1);
    assert_eq!(cached.inner().read_count("search"), 1);
    assert_eq!(cached.inner().read_count("show"), 1);

    cached.set_policy(CachePolicy::new(Duration::ZERO, 64));
    let report = cached
        .refresh_stale(&control(Duration::from_secs(60)))
        .expect("stale refresh");
    assert_eq!(report.refreshed, 3);
    assert_eq!(report.already_fresh, 0);
    assert_eq!(cached.inner().read_count("list"), 2);
    assert_eq!(cached.inner().read_count("search"), 2);
    assert_eq!(cached.inner().read_count("show"), 2);

    cached.inner_mut().set_fail_reads(true);
    let report = cached
        .refresh_stale(&control(Duration::from_secs(60)))
        .expect("offline refresh report");
    assert_eq!(report.refreshed, 0);
    assert_eq!(report.failures.len(), 3);
    assert_eq!(cached.last_read_status(), CacheStatus::StaleFallback);
}

#[test]
fn refresh_honors_cancellation_and_deadlines() {
    let mut cached = CachedSource::new(fake(), CachePolicy::new(Duration::ZERO, 64));
    cached.list().expect("list");
    cached.search("Contoso").expect("search");

    let token = CancellationToken::new();
    token.cancel();
    let error = cached
        .refresh_stale(&CallControl::new(Duration::from_secs(60), token))
        .expect_err("cancelled refresh");
    assert!(matches!(
        error,
        SourceError::Cancelled {
            operation: "refresh"
        }
    ));
    assert_eq!(cached.inner().read_count("list"), 1);

    let error = cached
        .refresh_stale(&control(Duration::ZERO))
        .expect_err("expired refresh");
    assert!(matches!(
        error,
        SourceError::Timeout {
            operation: "refresh"
        }
    ));
    assert_eq!(cached.inner().read_count("list"), 1);

    let token = CancellationToken::new();
    let hook_token = token.clone();
    cached
        .inner_mut()
        .set_read_hook(move |_| hook_token.cancel());
    let error = cached
        .refresh_stale(&CallControl::new(Duration::from_secs(60), token))
        .expect_err("cancel between keys");
    assert!(matches!(
        error,
        SourceError::Cancelled {
            operation: "refresh"
        }
    ));
    assert_eq!(cached.inner().read_count("list"), 2);
    assert_eq!(cached.inner().read_count("search"), 1);
}

#[test]
fn operation_reports_invalidate_but_denied_consent_does_not() {
    let mut cached = CachedSource::new(fake(), CachePolicy::new(Duration::from_secs(60), 64));
    cached.list().expect("list");
    cached.show(ID).expect("show");
    assert_eq!(cached.cached_entries(), 2);

    assert!(cached.install(details(), ConsentDecision::Denied).is_err());
    assert_eq!(cached.cached_entries(), 2);

    let report = cached
        .install(details(), approval(Operation::Install))
        .expect("already-installed report");
    assert_eq!(report.status, OperationStatus::Unknown);
    assert_eq!(cached.cached_entries(), 0);

    cached.list().expect("list after unknown");
    assert_eq!(cached.cached_entries(), 1);
    let report = cached
        .uninstall(details(), approval(Operation::Uninstall))
        .expect("uninstall");
    assert_eq!(report.status, OperationStatus::ReportedSuccess);
    assert_eq!(cached.cached_entries(), 0);
}

#[test]
fn search_cache_is_bounded_with_lru_eviction() {
    let mut cached = CachedSource::new(fake(), CachePolicy::new(Duration::from_secs(60), 2));

    cached.search("one").expect("one");
    cached.search("two").expect("two");
    cached.search("one").expect("one fresh");
    assert_eq!(cached.inner().read_count("search"), 2);
    cached.search("three").expect("three");
    assert_eq!(cached.cached_entries(), 2);

    cached.search("two").expect("two evicted");
    cached.search("one").expect("one evicted");
    assert_eq!(cached.inner().read_count("search"), 5);
    assert_eq!(cached.cached_entries(), 2);
}
