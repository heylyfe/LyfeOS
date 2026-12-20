use packages::{
    CallControl, CommandOutput, CommandRunner, ConsentApproval, ConsentDecision, ConsentError,
    ConsentPrompt, Operation, OperationStatus, Package, PackageDetails, SourceAdapter, SourceError,
    WingetAdapter,
};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::io;
use std::rc::Rc;
use std::time::Duration;

const LIST: &str = include_str!("fixtures/winget/list.txt");
const SEARCH: &str = include_str!("fixtures/winget/search.txt");
const SHOW: &str = include_str!("fixtures/winget/show.txt");
const INSTALL: &str = include_str!("fixtures/winget/install.txt");
const UNINSTALL: &str = include_str!("fixtures/winget/uninstall.txt");

#[derive(Clone, Debug, Eq, PartialEq)]
struct Call {
    program: String,
    args: Vec<String>,
    control: Option<Duration>,
}

#[derive(Default)]
struct State {
    calls: Vec<Call>,
    outputs: VecDeque<io::Result<CommandOutput>>,
}

#[derive(Clone, Default)]
struct RecordingRunner {
    state: Rc<RefCell<State>>,
}

impl RecordingRunner {
    fn new(outputs: Vec<CommandOutput>) -> Self {
        let runner = Self::default();
        runner.state.borrow_mut().outputs = outputs.into_iter().map(Ok).collect();
        runner
    }

    fn calls(&self) -> Vec<Call> {
        self.state.borrow().calls.clone()
    }
}

impl CommandRunner for RecordingRunner {
    fn run(
        &mut self,
        program: &str,
        args: &[String],
        control: Option<&CallControl>,
    ) -> io::Result<CommandOutput> {
        let mut state = self.state.borrow_mut();
        state.calls.push(Call {
            program: program.to_owned(),
            args: args.to_vec(),
            control: control.map(CallControl::timeout),
        });
        state
            .outputs
            .pop_front()
            .expect("a recorded command output")
    }
}

fn output(stdout: &str) -> CommandOutput {
    CommandOutput::new(true, Some(0), stdout.to_owned(), String::new())
}

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

fn details() -> PackageDetails {
    let mut package = Package::new(
        "JetBrains.Toolbox".to_owned(),
        "JetBrains Toolbox".to_owned(),
        "winget".to_owned(),
    );
    package.publisher = Some("JetBrains s.r.o.".to_owned());
    package.version = Some("1.21.9712".to_owned());
    let mut details = PackageDetails::new(package);
    details.dependencies = vec!["Package: JetBrains.Runtime".to_owned()];
    details.download_size_bytes = Some(67_100_000);
    details.installed_size_bytes = Some(67_100_000);
    details.requires_elevation = Some(false);
    details
}

fn approval(details: &PackageDetails, operation: Operation) -> ConsentDecision {
    let prompt = match operation {
        Operation::Install => ConsentPrompt::for_install(details),
        Operation::Uninstall => ConsentPrompt::for_uninstall(details),
        Operation::Update => unreachable!("update prompts are built by update plans"),
    }
    .expect("consent prompt");
    ConsentDecision::Approved(ConsentApproval::new(prompt, true, true))
}

#[test]
fn read_commands_use_winget_and_parse_recorded_output() {
    let runner = RecordingRunner::new(vec![output(LIST), output(SEARCH), output(SHOW)]);
    let mut adapter = WingetAdapter::new(runner.clone());

    assert_eq!(adapter.list().expect("list").len(), 1);
    assert_eq!(adapter.search("visual studio").expect("search").len(), 3);
    assert_eq!(
        adapter
            .show("Microsoft.VisualStudioCode")
            .expect("show")
            .package
            .id,
        "Microsoft.VisualStudioCode"
    );

    let calls = runner.calls();
    assert_eq!(calls.len(), 3);
    assert!(calls.iter().all(|call| call.program == "winget"));
    assert!(calls
        .iter()
        .all(|call| call.control == Some(Duration::from_secs(30))));
    assert_eq!(
        calls[0].args,
        strings(&["list", "--source", "winget", "--disable-interactivity"])
    );
    assert_eq!(
        calls[1].args,
        strings(&[
            "search",
            "--query",
            "visual studio",
            "--source",
            "winget",
            "--disable-interactivity"
        ])
    );
    assert_eq!(
        calls[2].args,
        strings(&[
            "show",
            "--id",
            "Microsoft.VisualStudioCode",
            "--exact",
            "--source",
            "winget",
            "--disable-interactivity"
        ])
    );
}

#[test]
fn denied_or_mismatched_consent_never_reaches_the_runner() {
    let runner = RecordingRunner::default();
    let mut adapter = WingetAdapter::new(runner.clone());

    let error = adapter
        .install(details(), ConsentDecision::Denied)
        .expect_err("denied install");
    assert!(matches!(error, SourceError::Consent(ConsentError::Denied)));

    let mut changed = details();
    changed.package.version = Some("9.0.0".to_owned());
    let error = adapter
        .install(details(), approval(&changed, Operation::Install))
        .expect_err("mismatched install");
    assert!(matches!(
        error,
        SourceError::Consent(ConsentError::PromptMismatch)
    ));
    assert!(runner.calls().is_empty());
}

#[test]
fn install_and_uninstall_use_the_approved_exact_version() {
    let runner = RecordingRunner::new(vec![output(INSTALL), output(UNINSTALL)]);
    let mut adapter = WingetAdapter::new(runner.clone());

    let install = adapter
        .install(details(), approval(&details(), Operation::Install))
        .expect("install");
    assert_eq!(install.status, OperationStatus::ReportedSuccess);
    let uninstall = adapter
        .uninstall(details(), approval(&details(), Operation::Uninstall))
        .expect("uninstall");
    assert_eq!(uninstall.status, OperationStatus::ReportedSuccess);

    let calls = runner.calls();
    assert!(calls.iter().all(|call| call.control.is_none()));
    assert_eq!(
        calls[0].args,
        strings(&[
            "install",
            "--id",
            "JetBrains.Toolbox",
            "--exact",
            "--version",
            "1.21.9712",
            "--source",
            "winget",
            "--disable-interactivity"
        ])
    );
    assert_eq!(
        calls[1].args,
        strings(&[
            "uninstall",
            "--id",
            "JetBrains.Toolbox",
            "--exact",
            "--version",
            "1.21.9712",
            "--source",
            "winget",
            "--disable-interactivity"
        ])
    );
    for forbidden in [
        "--silent",
        "--force",
        "--accept-source-agreements",
        "--accept-package-agreements",
        "--manifest",
        "--override",
    ] {
        assert!(calls
            .iter()
            .all(|call| !call.args.iter().any(|argument| argument == forbidden)));
    }
}

#[test]
fn successful_exit_without_a_marker_remains_unknown() {
    let runner = RecordingRunner::new(vec![output("Starting package install ...")]);
    let mut adapter = WingetAdapter::new(runner);

    let report = adapter
        .install(details(), approval(&details(), Operation::Install))
        .expect("install report");
    assert_eq!(report.status, OperationStatus::Unknown);
}

#[test]
fn failed_reads_and_invalid_ids_are_rejected() {
    let runner = RecordingRunner::new(vec![CommandOutput::new(
        false,
        Some(1),
        String::new(),
        "source disabled".to_owned(),
    )]);
    let mut adapter = WingetAdapter::new(runner.clone());

    let error = adapter.list().expect_err("failed list");
    assert!(matches!(
        error,
        SourceError::CommandFailed { code: Some(1), .. }
    ));
    assert!(adapter.show("--force").is_err());
    assert_eq!(runner.calls().len(), 1);
}

#[test]
fn show_rejects_a_different_package_identity() {
    let runner = RecordingRunner::new(vec![output(SHOW)]);
    let mut adapter = WingetAdapter::new(runner);

    assert!(matches!(
        adapter.show("Contoso.Other"),
        Err(SourceError::Parse(_))
    ));
}
