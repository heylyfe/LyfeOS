use automation_core::protocol::{read_request, write_response, WorkerResponse};
use automation_core::{ActionError, ActionOutput, Value};
use std::io;
#[cfg(any(target_os = "linux", windows))]
use std::process::{Command, Stdio};

fn main() {
    if let Err(error) = run() {
        eprintln!("fake worker failed: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), ActionError> {
    let request = read_request(io::stdin().lock())?;
    match request.action.kind.as_str() {
        "fake.success" => write_response(
            io::stdout().lock(),
            &WorkerResponse::Succeeded(ActionOutput::new("fake process completed")),
        ),
        "fake.failure" => write_response(
            io::stdout().lock(),
            &WorkerResponse::Failed("fake process failure".to_owned()),
        ),
        "fake.no_response" => {
            std::process::exit(0);
        }
        "fake.block" => {
            block(request.action.input.get("pid_file"));
            Ok(())
        }
        kind => write_response(
            io::stdout().lock(),
            &WorkerResponse::Failed(format!("Unknown fake action: {kind}")),
        ),
    }
}

fn block(pid_file: Option<&Value>) {
    #[cfg(target_os = "linux")]
    if let Some(Value::Text(path)) = pid_file {
        let mut grandchild = Command::new("sleep")
            .arg("60")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("fake grandchild should start");
        std::fs::write(path, format!("{} {}", std::process::id(), grandchild.id()))
            .expect("fake worker should write process IDs");
        let _ = grandchild.wait();
    }

    #[cfg(windows)]
    if let Some(Value::Text(path)) = pid_file {
        let mut grandchild = Command::new("ping")
            .args(["-n", "60", "127.0.0.1"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("fake grandchild should start");
        std::fs::write(path, format!("{} {}", std::process::id(), grandchild.id()))
            .expect("fake worker should write process IDs");
        let _ = grandchild.wait();
    }

    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = pid_file;
    }
    loop {
        std::thread::park();
    }
}
