#![cfg(feature = "network-trigger")]

use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use automation_core::{
    NetworkHealthTrigger, NetworkTriggerOn, NetworkTriggerSource, Trigger, TriggerKind,
    NETWORK_TRIGGER_SOURCE,
};
use network_diagnostics::{
    FakeClock, FakePingProbe, GamingHealthSource, GamingHealthState, GamingPingConfig,
    GamingPingMonitor, ProbeOutcome, ProbeTarget,
};

fn shared_monitor(
    outcomes: Vec<ProbeOutcome>,
    initial_count: usize,
) -> (Arc<Mutex<GamingPingMonitor>>, FakePingProbe, FakeClock) {
    let probe = FakePingProbe::new(outcomes);
    let clock = FakeClock::default();
    let mut monitor = GamingPingMonitor::new(
        GamingPingConfig::default(),
        ProbeTarget::Ip(IpAddr::V4(Ipv4Addr::new(192, 0, 2, 10))),
        probe.clone(),
        clock.clone(),
    )
    .unwrap();
    for index in 0..initial_count {
        if index != 0 {
            clock.advance(Duration::from_secs(2));
        }
        assert!(monitor.poll().unwrap().is_some());
    }
    (Arc::new(Mutex::new(monitor)), probe, clock)
}

fn poll_shared(
    monitor: &Arc<Mutex<GamingPingMonitor>>,
    clock: &FakeClock,
) -> network_diagnostics::GamingHealthSnapshot {
    clock.advance(Duration::from_secs(2));
    monitor
        .lock()
        .unwrap()
        .poll()
        .unwrap()
        .expect("interval elapsed")
}

fn replies(count: usize, first: u64, second: u64) -> Vec<ProbeOutcome> {
    (0..count)
        .map(|index| {
            ProbeOutcome::Reply(Duration::from_millis(if index % 2 == 0 {
                first
            } else {
                second
            }))
        })
        .collect()
}

#[test]
fn bad_transition_emits_existing_user_trigger_without_extra_probes() {
    let mut outcomes = replies(10, 20, 22);
    outcomes.extend(vec![ProbeOutcome::Reply(Duration::from_millis(20)); 9]);
    outcomes.push(ProbeOutcome::Timeout);
    let (monitor, probe, clock) = shared_monitor(outcomes, 10);
    let source: Arc<dyn GamingHealthSource> = monitor.clone();
    let mut trigger = NetworkHealthTrigger::new(source, NetworkTriggerOn::Bad);

    assert_eq!(trigger.poll_network_trigger(), None);
    let mut events = Vec::new();
    for _ in 0..10 {
        poll_shared(&monitor, &clock);
        events.extend(trigger.poll_network_trigger());
    }

    assert_eq!(events.len(), 1);
    let event = events.remove(0);
    assert_eq!(event.state, GamingHealthState::Bad);
    assert_eq!(event.sequence, 20);
    assert_eq!(event.trigger.source, NETWORK_TRIGGER_SOURCE);
    assert_eq!(event.trigger.event, "entered-bad");
    assert!(event.reason.contains("timed out"));
    assert_eq!(probe.call_count(), 20);

    let plan_trigger = Trigger::user_defined("network-bad", "Network bad", event.trigger);
    match plan_trigger.kind {
        TriggerKind::UserDefined(trigger) => {
            assert_eq!(trigger.source, NETWORK_TRIGGER_SOURCE);
            assert_eq!(trigger.event, "entered-bad");
        }
        TriggerKind::Manual => panic!("network event became a manual trigger"),
    }
}

#[test]
fn unstable_and_recovery_notifications_are_transition_edges() {
    let mut unstable_outcomes = replies(10, 20, 22);
    unstable_outcomes.extend(replies(10, 20, 60));
    let (unstable_monitor, _, unstable_clock) = shared_monitor(unstable_outcomes, 10);
    let source: Arc<dyn GamingHealthSource> = unstable_monitor.clone();
    let mut unstable_trigger = NetworkHealthTrigger::new(source, NetworkTriggerOn::Unstable);
    assert_eq!(unstable_trigger.poll(), None);
    let mut unstable_events = Vec::new();
    for _ in 0..10 {
        poll_shared(&unstable_monitor, &unstable_clock);
        unstable_events.extend(unstable_trigger.poll());
    }
    assert_eq!(unstable_events.len(), 1);
    assert_eq!(unstable_events[0].trigger.event, "entered-unstable");

    let mut recovery_outcomes = replies(10, 20, 60);
    recovery_outcomes.extend(replies(30, 20, 22));
    let (recovery_monitor, _, recovery_clock) = shared_monitor(recovery_outcomes, 10);
    let source: Arc<dyn GamingHealthSource> = recovery_monitor.clone();
    let mut recovery_trigger = NetworkHealthTrigger::new(source, NetworkTriggerOn::Good);
    assert_eq!(recovery_trigger.poll(), None);
    let mut recovery_events = Vec::new();
    for _ in 0..30 {
        poll_shared(&recovery_monitor, &recovery_clock);
        recovery_events.extend(recovery_trigger.poll());
    }
    assert_eq!(recovery_events.len(), 1);
    assert_eq!(recovery_events[0].trigger.event, "recovered-good");
    assert_eq!(recovery_events[0].state, GamingHealthState::Good);
}

#[test]
fn unknown_or_stale_data_resets_the_baseline_without_an_event() {
    let (monitor, probe, clock) = shared_monitor(replies(11, 20, 22), 10);
    let source: Arc<dyn GamingHealthSource> = monitor.clone();
    let mut trigger = NetworkHealthTrigger::new(source, NetworkTriggerOn::Good);
    assert_eq!(trigger.poll(), None);

    clock.advance(Duration::from_secs(11));
    assert_eq!(trigger.poll(), None);
    poll_shared(&monitor, &clock);
    assert_eq!(trigger.poll(), None);
    assert_eq!(probe.call_count(), 11);
}
