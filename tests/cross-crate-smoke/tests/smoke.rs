//! One scenario across Network, Automation, Resource Engine and JARVIS, on fakes
//! only: a game session starts, the network turns bad, Automation proposes a
//! dry run through the JARVIS adapter (nothing runs), the Resource Engine reads
//! the same network health without probing again, and the Resource Engine
//! policy moves JARVIS to core-only residency for the game and back afterwards.

use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use automation_core::{
    Action, ActionError, ActionId, ActionKind, ActionOutput, ActionPolicy, ActionPreview,
    ActionWorker, AuditEvent, AuditLog, CancellationToken, Core, JarvisCoreAdapter, MemoryAuditLog,
    NetworkHealthTrigger, NetworkTriggerOn, NetworkTriggerSource, Permission, Plan, Trigger,
    WorkerLauncher, NETWORK_TRIGGER_SOURCE,
};
use jarvis_core::{
    model::mock::{ScriptedProvider, ScriptedProviderHandle},
    CancelToken, Language, ModelManager, ModelRequest, ModelRole, ModelSpec, ResourcePolicy,
    ResourceState,
};
use network_diagnostics::{
    FakeClock, FakePingProbe, GamingHealthSource, GamingHealthState, GamingPingConfig,
    GamingPingMonitor, ProbeOutcome, ProbeTarget,
};
use resource_engine::{
    run_replay, ForegroundSignal, GpuMemorySignal, MemorySignal, NetworkHealthAdapter,
    NetworkHealthState, PolicyConfig, PolicyOutput, PowerSignal, ReplayEvent, ResidencyTier,
    SignalSample, GIB,
};
use resource_engine_jarvis::{AdapterError, JarvisResourceAdapter};

// ---------- Network (fake probe and clock) ----------

fn replies(count: usize) -> Vec<ProbeOutcome> {
    (0..count)
        .map(|i| ProbeOutcome::Reply(Duration::from_millis(if i % 2 == 0 { 20 } else { 22 })))
        .collect()
}

fn monitor(
    outcomes: Vec<ProbeOutcome>,
) -> (Arc<Mutex<GamingPingMonitor>>, FakePingProbe, FakeClock) {
    let probe = FakePingProbe::new(outcomes);
    let clock = FakeClock::default();
    let monitor = GamingPingMonitor::new(
        GamingPingConfig::default(),
        ProbeTarget::Ip(IpAddr::V4(Ipv4Addr::new(192, 0, 2, 10))),
        probe.clone(),
        clock.clone(),
    )
    .unwrap();
    (Arc::new(Mutex::new(monitor)), probe, clock)
}

fn poll(monitor: &Arc<Mutex<GamingPingMonitor>>, clock: &FakeClock, first: bool) {
    if !first {
        clock.advance(Duration::from_secs(2));
    }
    assert!(monitor.lock().unwrap().poll().unwrap().is_some());
}

// ---------- Automation (fake action that must never run) ----------

struct NeverRunPolicy;

impl ActionPolicy for NeverRunPolicy {
    fn required_permission(&self, _action: &Action) -> Result<Permission, ActionError> {
        Ok(permission())
    }

    fn describe(&self, action: &Action) -> Result<ActionPreview, ActionError> {
        Ok(ActionPreview {
            summary: format!("Pause background downloads ({})", action.id),
            undo_notes: "Resume downloads.".to_owned(),
        })
    }
}

struct CountingLauncher(Arc<Mutex<u32>>);

impl WorkerLauncher for CountingLauncher {
    fn launch(
        &self,
        _action: Action,
        _cancellation: &CancellationToken,
    ) -> Result<Box<dyn ActionWorker>, ActionError> {
        *self.0.lock().unwrap() += 1;
        Ok(Box::new(Done))
    }
}

struct Done;

impl ActionWorker for Done {
    fn wait(&mut self, _cancellation: &CancellationToken) -> Result<ActionOutput, ActionError> {
        Ok(ActionOutput::new("ran"))
    }
}

fn permission() -> Permission {
    Permission::new(
        automation_core::CapabilityId::from("capability:pause-downloads"),
        automation_core::ResourceId::from("resource:downloads"),
    )
}

// ---------- JARVIS (scripted model providers) and Resource Engine ----------

fn spec(id: &str, role: ModelRole) -> ModelSpec {
    ModelSpec {
        id: id.to_string(),
        role,
        estimated_resident_bytes: 1024 * 1024,
        estimated_dedicated_vram_bytes: 0,
        estimated_shared_vram_bytes: 0,
        context_tokens: 2048,
    }
}

fn jarvis() -> (
    JarvisResourceAdapter,
    ScriptedProviderHandle,
    ScriptedProviderHandle,
) {
    let noop = |t: &str| format!("{{\"type\":\"noop\",\"text\":\"{t}\"}}");
    let mut manager = ModelManager::default().with_reload_cooldown(Duration::from_secs(30));
    let (core_provider, core) = ScriptedProvider::repeating(noop("core"));
    let (spec_provider, specialist) = ScriptedProvider::repeating(noop("specialist"));
    manager
        .register(spec("core", ModelRole::Core), Box::new(core_provider))
        .unwrap();
    manager
        .register(
            spec("specialist", ModelRole::Specialist),
            Box::new(spec_provider),
        )
        .unwrap();
    let adapter = JarvisResourceAdapter::with_clock_origin(
        manager,
        ResourcePolicy::default(),
        Instant::now(),
    );
    (adapter, core, specialist)
}

fn request() -> ModelRequest {
    ModelRequest {
        system_prompt: "smoke".to_string(),
        input: "smoke".to_string(),
        language: Language::English,
        context: Vec::new(),
        tools: Vec::new(),
        max_output_bytes: 16 * 1024,
        allow_escalation: false,
    }
}

fn sample(at: u64, game: bool) -> SignalSample {
    SignalSample {
        at: Duration::from_secs(at),
        memory: MemorySignal {
            commit_bytes: 4 * GIB,
            commit_limit_bytes: 16 * GIB,
            available_bytes: 8 * GIB,
            low_memory_event: false,
        },
        cpu_utilization: None,
        gpu_utilization: None,
        gpu_memory: GpuMemorySignal {
            local_usage_bytes: Some(GIB),
            local_budget_bytes: Some(8 * GIB),
            non_local_usage_bytes: Some(GIB),
            non_local_budget_bytes: Some(8 * GIB),
            budget_changed: false,
        },
        foreground: if game {
            ForegroundSignal::GameEvidence
        } else {
            ForegroundSignal::NoGameEvidence
        },
        power: PowerSignal::Ac,
        idle_profile: false,
    }
}

fn apply(adapter: &mut JarvisResourceAdapter, output: &PolicyOutput) {
    adapter
        .apply(
            &output.directive,
            output.directive.issued_at,
            &CancelToken::new(),
        )
        .unwrap();
}

#[test]
fn bad_network_during_a_game_is_proposed_not_run_and_jarvis_steps_aside() {
    // 1. Network: ten good replies form the baseline, then the link times out.
    let mut outcomes = replies(10);
    outcomes.extend(vec![ProbeOutcome::Reply(Duration::from_millis(20)); 9]);
    outcomes.push(ProbeOutcome::Timeout);
    let (monitor, probe, clock) = monitor(outcomes);
    for i in 0..10 {
        poll(&monitor, &clock, i == 0);
    }
    let source: Arc<dyn GamingHealthSource> = monitor.clone();

    // 2. Automation watches the same monitor; Resource Engine reads it too.
    let mut trigger = NetworkHealthTrigger::new(Arc::clone(&source), NetworkTriggerOn::Bad);
    let network_adapter = NetworkHealthAdapter::new(Arc::clone(&source));
    assert_eq!(
        trigger.poll_network_trigger(),
        None,
        "baseline is not an event"
    );
    assert_eq!(network_adapter.read().state, Some(NetworkHealthState::Good));

    let mut events = Vec::new();
    for _ in 0..10 {
        poll(&monitor, &clock, false);
        events.extend(trigger.poll_network_trigger());
    }
    assert_eq!(events.len(), 1, "one edge, not one event per sample");
    let event = events.remove(0);
    assert_eq!(event.state, GamingHealthState::Bad);
    assert_eq!(event.trigger.source, NETWORK_TRIGGER_SOURCE);

    let signal = network_adapter.read();
    assert_eq!(signal.state, Some(NetworkHealthState::Bad));
    assert!(signal.fresh);
    assert_eq!(
        probe.call_count(),
        20,
        "readers (Automation trigger, Resource Engine adapter) never probe"
    );

    // 3. Automation: JARVIS may only propose. The dry run is executable, but no
    //    worker starts and the audit log records a dry run and no run.
    let audit: Arc<dyn AuditLog> = Arc::new(MemoryAuditLog::default());
    let launches = Arc::new(Mutex::new(0));
    let mut builder = Core::builder(Arc::clone(&audit));
    builder
        .register_action(
            ActionKind::from("pause-downloads"),
            Arc::new(NeverRunPolicy),
            Arc::new(CountingLauncher(Arc::clone(&launches))),
        )
        .unwrap();
    let core = builder.build();
    let plan = Plan::new(
        "network-bad-plan",
        "Pause downloads when the game connection goes bad",
        Trigger::user_defined("network-bad", "Network bad", event.trigger),
        vec![Action::new(
            ActionId::from("pause-1"),
            ActionKind::from("pause-downloads"),
            permission(),
            "Game connection went bad".to_owned(),
        )],
    );
    let report = JarvisCoreAdapter::new(core.api())
        .propose_plan(&plan)
        .unwrap();
    assert!(report.is_executable());
    assert_eq!(report.actions.len(), 1);
    assert_eq!(
        *launches.lock().unwrap(),
        0,
        "a JARVIS proposal must not run anything"
    );
    let entries = audit.entries().unwrap();
    assert!(entries.iter().any(|e| e.event == AuditEvent::DryRun));
    assert!(!entries.iter().any(|e| e.event == AuditEvent::RunStarted));

    // 4. Resource Engine + JARVIS: the game takes the foreground, JARVIS drops
    //    to core-only, refuses to reload the specialist during the game and its
    //    cooldown, and comes back to normal afterwards.
    let outputs = run_replay(
        PolicyConfig::default(),
        [
            (0, false),
            (1, true),
            (6, true),
            (7, false),
            (22, false),
            (52, false),
        ]
        .into_iter()
        .map(|(at, game)| ReplayEvent::new(sample(at, game)))
        .collect(),
    )
    .unwrap()
    .outputs;
    let (mut jarvis, core_model, specialist) = jarvis();
    apply(&mut jarvis, &outputs[0]);
    for id in ["core", "specialist"] {
        jarvis
            .complete(id, &request(), Duration::ZERO, &CancelToken::new())
            .unwrap();
    }
    assert!(core_model.is_loaded() && specialist.is_loaded());

    apply(&mut jarvis, &outputs[1]);
    apply(&mut jarvis, &outputs[2]);
    assert_eq!(jarvis.state(), ResourceState::Gaming);
    assert_eq!(jarvis.residency_tier(), ResidencyTier::CoreOnly);
    assert!(
        core_model.is_loaded(),
        "the core model stays for voice commands"
    );
    assert!(!specialist.is_loaded());
    assert!(matches!(
        jarvis.complete(
            "specialist",
            &request(),
            Duration::from_secs(6),
            &CancelToken::new()
        ),
        Err(AdapterError::LoadRefused { .. })
    ));

    for output in &outputs[3..] {
        apply(&mut jarvis, output);
    }
    assert_eq!(jarvis.state(), ResourceState::Normal);
    assert_eq!(specialist.load_count(), 1, "no reload while gaming");

    // Nothing in this scenario probed the network beyond the monitor's own polls.
    assert_eq!(probe.call_count(), 20);
}
