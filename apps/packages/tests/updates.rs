mod common;

use common::TestDir;
use packages::{
    authorize_batch_update, check_updates, plan_batch_update, plan_updates, BatchUpdatePlan,
    CachePolicy, CacheStatus, CachedSource, CallControl, CommandOutput, CommandRunner,
    ConsentApproval, ConsentDecision, ConsentError, FakeSource, Operation, Package, PackageDetails,
    PinStatus, PinStore, SkipReason, SourceError, UpdateCandidate, UpdateCommandPlanner,
    WingetAdapter,
};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::io;
use std::rc::Rc;
use std::time::Duration;

const FIXTURE: &str = include_str!("fixtures/updates.txt");

fn nonempty(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| value.to_owned())
}

fn fixture() -> (CachedSource<FakeSource>, PinStore, TestDir) {
    let directory = TestDir::new("update-flow");
    let mut packages = Vec::new();
    let mut pin_records = Vec::new();
    for line in FIXTURE.lines().skip(1) {
        let fields: Vec<&str> = line.split('|').collect();
        assert_eq!(fields.len(), 7);
        let id = fields[0];
        let mut package = Package::new(id.to_owned(), fields[1].to_owned(), fields[3].to_owned());
        package.publisher = nonempty(fields[2]);
        package.version = nonempty(fields[4]);
        package.available_version = nonempty(fields[5]);
        let mut details = PackageDetails::new(package);
        details.dependencies = vec![format!("Package: {id}.Runtime")];
        details.download_size_bytes = Some(1_000);
        details.installed_size_bytes = Some(2_000);
        details.requires_elevation = Some(false);
        packages.push(details);
        if let Some(version) = nonempty(fields[6]) {
            pin_records.push((fields[3].to_owned(), id.to_owned(), version));
        }
    }
    let ids: Vec<String> = packages
        .iter()
        .map(|details| details.package.id.clone())
        .collect();
    let mut fake = FakeSource::new(packages);
    for id in ids {
        fake.set_installed(&id, true);
    }
    let mut pins = PinStore::load(directory.path().join("pins.db")).expect("pin store");
    for (source, id, version) in pin_records {
        pins.pin(&source, &id, &version, Some("fixture hold".to_owned()))
            .expect("fixture pin");
    }
    (
        CachedSource::new(fake, CachePolicy::new(Duration::from_secs(60), 64)),
        pins,
        directory,
    )
}

fn expected_args(candidate: &UpdateCandidate) -> Vec<String> {
    vec![
        "upgrade".to_owned(),
        "--id".to_owned(),
        candidate.id.clone(),
        "--exact".to_owned(),
        "--version".to_owned(),
        candidate.available_version.clone(),
        "--source".to_owned(),
        candidate.source.clone(),
        "--disable-interactivity".to_owned(),
    ]
}

fn planned_ids(plan: &BatchUpdatePlan) -> Vec<&str> {
    plan.planned()
        .iter()
        .map(|planned| planned.candidate().id.as_str())
        .collect()
}

fn skipped_ids(plan: &BatchUpdatePlan) -> Vec<&str> {
    plan.skipped()
        .iter()
        .map(|skipped| skipped.candidate().id.as_str())
        .collect()
}

fn decisions_for(plan: &BatchUpdatePlan) -> BTreeMap<String, ConsentDecision> {
    plan.planned()
        .iter()
        .map(|planned| {
            let decision = ConsentDecision::Approved(ConsentApproval::new(
                planned.consent_prompt().clone(),
                true,
                true,
            ));
            (planned.candidate().key(), decision)
        })
        .collect()
}

#[test]
fn check_updates_returns_risk_sorted_candidates_and_reuses_cache() {
    let (mut source, pins, _directory) = fixture();

    let candidates = check_updates(&mut source, &pins).expect("update candidates");
    let ids: Vec<&str> = candidates
        .iter()
        .map(|candidate| candidate.id.as_str())
        .collect();
    assert_eq!(
        ids,
        vec![
            "Contoso.Pinned",
            "Contoso.Editor",
            "Contoso.Unknown",
            "Contoso.UnknownCurrent",
            "Contoso.Stable"
        ]
    );
    assert_eq!(
        candidates[0].pin_status,
        PinStatus::Pinned {
            version: "1.0.0".to_owned(),
            update_allowed: false
        }
    );
    assert!(candidates[0].risk.pinned);
    assert!(candidates[1].risk.major_version);
    assert_eq!(candidates[1].current_version.as_deref(), Some("1.9.0"));
    assert_eq!(candidates[1].available_version, "2.0.0");
    assert_eq!(candidates[1].source, "fake");
    assert!(candidates[2].risk.unknown_publisher);
    assert_eq!(candidates[2].publisher, None);
    assert!(candidates[3].risk.unknown_current_version);
    assert_eq!(candidates[3].current_version, None);
    assert_eq!(candidates[4].risk.score(), 0);
    assert_eq!(source.inner().read_count("list"), 1);
    assert_eq!(source.inner().read_count("show"), 5);

    let refreshed = check_updates(&mut source, &pins).expect("cached update candidates");
    assert!(refreshed
        .iter()
        .all(|candidate| candidate.cache_status == CacheStatus::Fresh));
    assert_eq!(source.inner().read_count("list"), 1);
    assert_eq!(source.inner().read_count("show"), 5);
}

#[test]
fn dry_run_plan_skips_blocked_packages_and_lists_exact_commands() {
    let (mut source, pins, _directory) = fixture();
    let candidates = check_updates(&mut source, &pins).expect("update candidates");

    let plan = plan_batch_update(&source, &candidates).expect("dry-run plan");
    assert_eq!(
        planned_ids(&plan),
        vec!["Contoso.Editor", "Contoso.Unknown", "Contoso.Stable"]
    );
    assert_eq!(
        skipped_ids(&plan),
        vec!["Contoso.Pinned", "Contoso.UnknownCurrent"]
    );
    assert!(matches!(
        plan.skipped()[0].reason(),
        SkipReason::PinBlocked { version } if version == "1.0.0"
    ));
    assert_eq!(
        plan.skipped()[1].reason(),
        &SkipReason::UnknownCurrentVersion
    );

    for planned in plan.planned() {
        let candidate = planned.candidate();
        assert_eq!(planned.command().program(), "fake");
        assert_eq!(planned.command().args(), expected_args(candidate));
        assert_eq!(planned.consent_prompt().operation, Operation::Update);
        assert_eq!(
            planned.consent_prompt().version,
            candidate.available_version
        );
        assert_eq!(
            planned.consent_prompt().dependencies,
            candidate.details.dependencies
        );
        for forbidden in [
            "--silent",
            "--force",
            "--accept-source-agreements",
            "--accept-package-agreements",
        ] {
            assert!(!planned
                .command()
                .args()
                .iter()
                .any(|argument| argument == forbidden));
        }
    }
    assert_eq!(plan.planned()[1].consent_prompt().publisher, "Not reported");
    assert_eq!(
        plan.planned()[0].command().render(),
        "fake upgrade --id Contoso.Editor --exact --version 2.0.0 --source fake --disable-interactivity"
    );
}

#[test]
fn end_to_end_authorization_returns_only_approved_command_data() {
    let (mut source, pins, _directory) = fixture();
    let plan = plan_updates(&mut source, &pins).expect("end-to-end plan");
    let decisions = decisions_for(&plan);

    let authorized =
        authorize_batch_update(&plan, &pins, &decisions).expect("authorized dry-run commands");
    assert_eq!(authorized.commands().len(), plan.planned().len());
    for (authorized, planned) in authorized.commands().iter().zip(plan.planned()) {
        assert_eq!(authorized.candidate_key(), planned.candidate().key());
        assert_eq!(authorized.command(), planned.command());
        assert_eq!(authorized.consent_prompt(), planned.consent_prompt());
    }
    assert!(source.inner().operations().is_empty());
}

#[test]
fn authorization_rejects_missing_mismatched_and_extra_decisions() {
    let (mut source, pins, _directory) = fixture();
    let plan = plan_updates(&mut source, &pins).expect("plan");
    let key = plan.planned()[0].candidate().key();
    let mut decisions = decisions_for(&plan);

    decisions.remove(&key);
    assert!(matches!(
        authorize_batch_update(&plan, &pins, &decisions),
        Err(SourceError::Consent(ConsentError::MissingDecision(missing))) if missing == key
    ));

    let mut decisions = decisions_for(&plan);
    let mut changed_prompt = plan.planned()[0].consent_prompt().clone();
    changed_prompt.version = "9.9.9".to_owned();
    decisions.insert(
        key,
        ConsentDecision::Approved(ConsentApproval::new(changed_prompt, true, true)),
    );
    assert!(matches!(
        authorize_batch_update(&plan, &pins, &decisions),
        Err(SourceError::Consent(ConsentError::PromptMismatch))
    ));

    let mut decisions = decisions_for(&plan);
    decisions.insert("fake/NotPlanned".to_owned(), ConsentDecision::Denied);
    assert!(matches!(
        authorize_batch_update(&plan, &pins, &decisions),
        Err(SourceError::InvalidInput(_))
    ));
}

#[test]
fn authorization_rechecks_pins_after_planning() {
    let (mut source, mut pins, _directory) = fixture();
    let plan = plan_updates(&mut source, &pins).expect("plan");
    let decisions = decisions_for(&plan);
    let stable_key = plan
        .planned()
        .iter()
        .find(|planned| planned.candidate().id == "Contoso.Stable")
        .expect("stable planned update")
        .candidate()
        .key();
    pins.pin("fake", "Contoso.Stable", "1.0.0", None)
        .expect("new pin");

    assert!(matches!(
        authorize_batch_update(&plan, &pins, &decisions),
        Err(SourceError::Consent(ConsentError::PinBlocked(key))) if key == stable_key
    ));
}

#[test]
fn stale_candidates_are_labelled_and_never_planned() {
    let (mut source, pins, _directory) = fixture();
    check_updates(&mut source, &pins).expect("warm cache");
    source.set_policy(CachePolicy::new(Duration::ZERO, 64));
    source.inner_mut().set_fail_reads(true);

    let candidates = check_updates(&mut source, &pins).expect("stale candidates");
    assert!(candidates
        .iter()
        .all(|candidate| candidate.cache_status == CacheStatus::StaleFallback));
    let plan = plan_batch_update(&source, &candidates).expect("stale plan");
    assert!(plan.is_empty());
    assert_eq!(plan.skipped().len(), candidates.len());
    assert!(plan
        .skipped()
        .iter()
        .all(|skipped| skipped.reason() == &SkipReason::StaleCache));
}

#[derive(Clone, Default)]
struct NoopRunner {
    called: Rc<Cell<bool>>,
}

impl CommandRunner for NoopRunner {
    fn run(
        &mut self,
        _program: &str,
        _args: &[String],
        _control: Option<&CallControl>,
    ) -> io::Result<CommandOutput> {
        self.called.set(true);
        Err(io::Error::other("dry-run command was executed"))
    }
}

#[test]
fn winget_commands_are_exact_and_never_executed() {
    let (mut source, pins, _directory) = fixture();
    let candidates = check_updates(&mut source, &pins).expect("candidates");
    let mut candidate = candidates
        .iter()
        .find(|candidate| candidate.id == "Contoso.Editor")
        .expect("editor candidate")
        .clone();
    candidate.source = "winget".to_owned();
    candidate.details.package.source = "winget".to_owned();
    let runner = NoopRunner::default();
    let called = runner.called.clone();
    let adapter = WingetAdapter::new(runner);

    let command = adapter.update_command(&candidate).expect("WinGet command");
    assert_eq!(command.program(), "winget");
    assert_eq!(command.args(), expected_args(&candidate));
    assert!(!called.get());

    candidate.available_version = "2.0 Preview 1".to_owned();
    let command = adapter.update_command(&candidate).expect("preview command");
    assert!(command.render().contains("\"2.0 Preview 1\""));
    assert!(!called.get());
}
