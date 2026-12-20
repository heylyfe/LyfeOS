mod common;

use std::time::Instant;

use common::{budget, model_request, model_spec};
use jarvis_core::{
    model::mock::ScriptedProvider, CancelToken, CoreError, ModelManager, ModelRole, ResourceUsage,
};

#[test]
fn resident_rss_is_not_misclassified_as_private_resident_memory() {
    let usage = ResourceUsage {
        resident_bytes: Some(100 * 1024 * 1024),
        private_resident_bytes: Some(20 * 1024 * 1024),
        shared_resident_bytes: Some(80 * 1024 * 1024),
        ..ResourceUsage::default()
    };
    let mut cap = budget(100 * 1024 * 1024);
    cap.private_resident_bytes = 20 * 1024 * 1024;
    assert!(!usage.exceeds(cap));

    cap.private_resident_bytes = 19 * 1024 * 1024;
    assert!(usage.exceeds(cap));
    cap.private_resident_bytes = 20 * 1024 * 1024;
    cap.resident_bytes = 99 * 1024 * 1024;
    assert!(usage.exceeds(cap));
}

#[test]
fn windows_like_measurements_keep_unavailable_fields_explicit() {
    let usage = ResourceUsage {
        resident_bytes: Some(50 * 1024 * 1024),
        private_resident_bytes: None,
        shared_resident_bytes: None,
        private_commit_bytes: Some(40 * 1024 * 1024),
        virtual_bytes: None,
        ..ResourceUsage::default()
    };
    let mut cap = budget(100 * 1024 * 1024);
    cap.private_resident_bytes = u64::MAX;
    cap.shared_resident_bytes = u64::MAX;
    assert!(usage.reporting_complete(cap));
    assert!(!usage.exceeds(cap));
    assert_eq!(usage.private_commit_bytes, Some(40 * 1024 * 1024));
    assert_eq!(usage.virtual_bytes, None);

    cap.private_resident_bytes = 10 * 1024 * 1024;
    assert_eq!(usage.missing_for(cap), Some("private resident memory"));
    assert!(usage.exceeds(cap));

    cap.private_resident_bytes = u64::MAX;
    cap.virtual_bytes = 1024 * 1024 * 1024;
    assert_eq!(usage.missing_for(cap), Some("virtual memory"));
    assert!(usage.exceeds(cap));
}

#[test]
fn finite_budget_rejects_missing_optional_telemetry_and_evicts() {
    let mut manager = ModelManager::default();
    let (provider, handle) =
        ScriptedProvider::repeating("{\"type\":\"noop\",\"text\":\"noop\"}".to_string());
    manager
        .register(
            model_spec("missing-split", ModelRole::Core, 1024),
            Box::new(provider.with_usage(ResourceUsage {
                resident_bytes: Some(1024),
                private_resident_bytes: None,
                ..ResourceUsage::default()
            })),
        )
        .unwrap();
    let error = manager
        .complete(
            "missing-split",
            &model_request("missing-split"),
            jarvis_core::ResourceState::Normal,
            budget(10 * 1024 * 1024),
            Instant::now(),
            &CancelToken::new(),
        )
        .unwrap_err();
    assert!(matches!(error, CoreError::ResourceExceeded(_)));
    assert!(error.to_string().contains("private resident memory"));
    assert!(!handle.is_loaded());
    assert_eq!(handle.unload_count(), 1);
}

#[test]
fn unavailable_aggregate_does_not_become_zero() {
    let unknown = ResourceUsage {
        private_resident_bytes: None,
        ..ResourceUsage::default()
    };
    let cap = budget(1024);
    assert!(unknown.exceeds(cap));

    let mut unlimited = cap;
    unlimited.private_resident_bytes = u64::MAX;
    assert!(!unknown.exceeds(unlimited));
    assert_eq!(unknown.private_resident_bytes, None);
}
