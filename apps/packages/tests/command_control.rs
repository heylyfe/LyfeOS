use packages::{
    CallControl, CancellationToken, CommandOutput, CommandRunner, SourceAdapter, SourceError,
    SystemCommandRunner, WingetAdapter,
};
use std::io;
use std::thread;
use std::time::{Duration, Instant};

#[test]
#[ignore]
fn controlled_child_sleeps() {
    thread::sleep(Duration::from_secs(30));
}

#[test]
#[ignore]
fn controlled_child_succeeds() {
    println!("child-ok");
    println!("{}", "x".repeat(256 * 1024));
}

fn child_program() -> String {
    std::env::current_exe()
        .expect("current test executable")
        .to_string_lossy()
        .into_owned()
}

fn child_args(test_name: &str) -> Vec<String> {
    [test_name, "--exact", "--ignored", "--nocapture"]
        .iter()
        .map(|value| (*value).to_owned())
        .collect()
}

fn run_child(test_name: &str, control: &CallControl) -> io::Result<CommandOutput> {
    SystemCommandRunner.run(&child_program(), &child_args(test_name), Some(control))
}

#[test]
fn controlled_runner_captures_successful_output() {
    let output = run_child(
        "controlled_child_succeeds",
        &CallControl::new(Duration::from_secs(5), CancellationToken::new()),
    )
    .expect("successful child");

    assert!(output.success);
    assert!(output.stdout.contains("child-ok"));
    assert!(output.stdout.len() >= 256 * 1024);
}

#[test]
fn controlled_runner_times_out_and_waits_for_child() {
    let started = Instant::now();
    let error = run_child(
        "controlled_child_sleeps",
        &CallControl::new(Duration::from_millis(100), CancellationToken::new()),
    )
    .expect_err("child timeout");

    assert_eq!(error.kind(), io::ErrorKind::TimedOut);
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn controlled_runner_honors_cancellation() {
    let token = CancellationToken::new();
    let cancel = token.clone();
    let canceller = thread::spawn(move || {
        thread::sleep(Duration::from_millis(100));
        cancel.cancel();
    });
    let started = Instant::now();
    let error = run_child(
        "controlled_child_sleeps",
        &CallControl::new(Duration::from_secs(30), token),
    )
    .expect_err("child cancellation");
    canceller.join().expect("canceller thread");

    assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn pre_cancelled_control_does_not_start_the_child() {
    let token = CancellationToken::new();
    token.cancel();
    let started = Instant::now();
    let error = run_child(
        "controlled_child_succeeds",
        &CallControl::new(Duration::from_secs(5), token),
    )
    .expect_err("pre-cancelled child");

    assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    assert!(started.elapsed() < Duration::from_secs(1));
}

struct ErrorRunner;

impl CommandRunner for ErrorRunner {
    fn run(
        &mut self,
        program: &str,
        _args: &[String],
        control: Option<&CallControl>,
    ) -> io::Result<CommandOutput> {
        assert_eq!(program, "winget");
        let control = control.expect("read control");
        assert_eq!(control.timeout(), Duration::from_millis(25));
        if control.is_cancelled() {
            Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "cancelled by test",
            ))
        } else {
            Err(io::Error::new(io::ErrorKind::TimedOut, "slow test"))
        }
    }
}

#[test]
fn winget_maps_read_timeout_and_cancellation() {
    let mut adapter = WingetAdapter::new(ErrorRunner).with_read_timeout(Duration::from_millis(25));

    assert!(matches!(
        adapter.list(),
        Err(SourceError::Timeout { operation: "list" })
    ));

    let token = adapter.cancellation_token();
    token.cancel();
    assert!(matches!(
        adapter.list(),
        Err(SourceError::Cancelled { operation: "list" })
    ));
}
