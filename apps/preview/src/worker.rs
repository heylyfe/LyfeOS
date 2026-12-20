use crate::renderer::Renderer;
use crate::{preview_bytes_page, Preview, PreviewError, PreviewKind, PreviewOptions};
use bincode::Options as _;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

const PROTOCOL_VERSION: u32 = 2;
const MAX_HEADER_BYTES: usize = 4096;

#[derive(Debug, Serialize, Deserialize)]
struct WorkerHeader {
    version: u32,
    kind: PreviewKind,
    page: u32,
    options: PreviewOptions,
}

#[derive(Debug, Serialize, Deserialize)]
struct WorkerResponse {
    result: Result<Preview, String>,
}

#[derive(Debug, Clone)]
pub struct ProcessRenderer {
    worker_path: PathBuf,
}

impl ProcessRenderer {
    pub fn new(worker_path: impl AsRef<Path>) -> Self {
        Self {
            worker_path: worker_path.as_ref().to_path_buf(),
        }
    }
}

impl Renderer for ProcessRenderer {
    fn render(
        &self,
        kind: PreviewKind,
        bytes: &[u8],
        options: &PreviewOptions,
    ) -> Result<Preview, PreviewError> {
        self.render_page(kind, bytes, 0, options)
    }

    fn render_page(
        &self,
        kind: PreviewKind,
        bytes: &[u8],
        page: u32,
        options: &PreviewOptions,
    ) -> Result<Preview, PreviewError> {
        if !cfg!(target_os = "linux") {
            return Err(PreviewError::SandboxUnavailable(
                "the Windows Job Object/WFP backend is not implemented in this core increment"
                    .to_string(),
            ));
        }
        options.validate()?;
        if bytes.len() > options.max_input_bytes {
            return Err(PreviewError::InputTooLarge {
                limit: options.max_input_bytes,
            });
        }
        let header = WorkerHeader {
            version: PROTOCOL_VERSION,
            kind,
            page,
            options: options.clone(),
        };
        let header = codec()
            .serialize(&header)
            .map_err(|error| PreviewError::WorkerProtocol(error.to_string()))?;
        if header.len() > MAX_HEADER_BYTES {
            return Err(PreviewError::WorkerProtocol(
                "request header exceeds 4096 bytes".to_string(),
            ));
        }

        let mut child = Command::new(&self.worker_path)
            .arg("--memory-limit")
            .arg(options.max_worker_memory_bytes.to_string())
            .arg("--cpu-seconds")
            .arg(options.worker_cpu_seconds.to_string())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let mut stdin = child.stdin.take().ok_or_else(|| {
            PreviewError::WorkerProtocol("worker stdin was not captured".to_string())
        })?;
        let stdout = child.stdout.take().ok_or_else(|| {
            PreviewError::WorkerProtocol("worker stdout was not captured".to_string())
        })?;
        let input = bytes.to_vec();
        let response_limit = options.max_worker_response_bytes;

        let (wait_result, write_result, read_result) = std::thread::scope(|scope| {
            let writer = scope.spawn(move || -> Result<(), PreviewError> {
                stdin.write_all(&(header.len() as u32).to_le_bytes())?;
                stdin.write_all(&header)?;
                stdin.write_all(&(input.len() as u64).to_le_bytes())?;
                stdin.write_all(&input)?;
                stdin.flush()?;
                Ok(())
            });
            let reader = scope.spawn(move || -> Result<Vec<u8>, PreviewError> {
                let mut response = Vec::new();
                let limit = u64::try_from(response_limit)
                    .unwrap_or(u64::MAX)
                    .saturating_add(1);
                stdout.take(limit).read_to_end(&mut response)?;
                Ok(response)
            });
            let wait_result = wait_for_child(&mut child, options.worker_timeout);
            let write_result = writer
                .join()
                .map_err(|_| PreviewError::WorkerProtocol("writer thread panicked".to_string()));
            let read_result = reader
                .join()
                .map_err(|_| PreviewError::WorkerProtocol("reader thread panicked".to_string()));
            (wait_result, write_result, read_result)
        });

        let status = wait_result?;
        write_result??;
        let response = read_result??;
        if !status.success() {
            return Err(PreviewError::WorkerCrashed);
        }
        if response.len() > options.max_worker_response_bytes {
            return Err(PreviewError::LimitExceeded("worker response cap"));
        }
        let response: WorkerResponse = codec()
            .with_limit(options.max_worker_response_bytes as u64)
            .deserialize(&response)
            .map_err(|error| PreviewError::WorkerProtocol(error.to_string()))?;
        response.result.map_err(PreviewError::Worker)
    }
}

fn wait_for_child(child: &mut Child, timeout: Duration) -> Result<ExitStatus, PreviewError> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status);
        }
        let elapsed = start.elapsed();
        if elapsed >= timeout {
            child.kill()?;
            let _ = child.wait();
            return Err(PreviewError::WorkerTimeout);
        }
        std::thread::sleep(Duration::from_millis(5).min(timeout - elapsed));
    }
}

fn codec() -> impl bincode::Options {
    bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .reject_trailing_bytes()
}

pub fn worker_main() -> i32 {
    let (memory_bytes, cpu_seconds, self_test) = match parse_args() {
        Ok(arguments) => arguments,
        Err(error) => {
            eprintln!("{error}");
            return 2;
        }
    };
    if let Err(error) = crate::sandbox::initialize(memory_bytes, cpu_seconds) {
        eprintln!("{error}");
        return 3;
    }
    if self_test {
        return match crate::sandbox::self_test(memory_bytes, cpu_seconds) {
            Ok(()) => 0,
            Err(error) => {
                eprintln!("{error}");
                4
            }
        };
    }
    match run_worker() {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("{error}");
            1
        }
    }
}

fn parse_args() -> Result<(u64, u64, bool), String> {
    let mut memory = None;
    let mut cpu = None;
    let mut self_test = false;
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--memory-limit" => {
                let value = arguments
                    .next()
                    .ok_or_else(|| "missing memory limit".to_string())?;
                memory = Some(
                    value
                        .parse::<u64>()
                        .map_err(|_| "invalid memory limit".to_string())?,
                );
            }
            "--cpu-seconds" => {
                let value = arguments
                    .next()
                    .ok_or_else(|| "missing CPU limit".to_string())?;
                cpu = Some(
                    value
                        .parse::<u64>()
                        .map_err(|_| "invalid CPU limit".to_string())?,
                );
            }
            "--self-test" => self_test = true,
            _ => return Err(format!("unknown argument: {argument}")),
        }
    }
    Ok((
        memory.ok_or_else(|| "missing memory limit".to_string())?,
        cpu.ok_or_else(|| "missing CPU limit".to_string())?,
        self_test,
    ))
}

fn run_worker() -> Result<(), PreviewError> {
    let stdin = std::io::stdin();
    let mut stdin = stdin.lock();
    let (kind, page, options, input) = read_request(&mut stdin)?;
    let response = WorkerResponse {
        result: preview_bytes_page(kind, &input, page, &options).map_err(|error| error.to_string()),
    };
    let mut encoded = codec()
        .serialize(&response)
        .map_err(|error| PreviewError::WorkerProtocol(error.to_string()))?;
    if encoded.len() > options.max_worker_response_bytes {
        encoded = codec()
            .serialize(&WorkerResponse {
                result: Err("worker response cap exceeded".to_string()),
            })
            .map_err(|error| PreviewError::WorkerProtocol(error.to_string()))?;
    }
    if encoded.len() > options.max_worker_response_bytes {
        return Err(PreviewError::LimitExceeded("worker response cap"));
    }
    let stdout = std::io::stdout();
    let mut stdout = stdout.lock();
    stdout.write_all(&encoded)?;
    stdout.flush()?;
    Ok(())
}

fn read_request(
    reader: &mut impl Read,
) -> Result<(PreviewKind, u32, PreviewOptions, Vec<u8>), PreviewError> {
    let mut length = [0_u8; 4];
    reader.read_exact(&mut length)?;
    let length = u32::from_le_bytes(length) as usize;
    if length == 0 || length > MAX_HEADER_BYTES {
        return Err(PreviewError::WorkerProtocol(
            "invalid request header length".to_string(),
        ));
    }
    let mut header = vec![0_u8; length];
    reader.read_exact(&mut header)?;
    let header: WorkerHeader = codec()
        .with_limit(MAX_HEADER_BYTES as u64)
        .deserialize(&header)
        .map_err(|error| PreviewError::WorkerProtocol(error.to_string()))?;
    if header.version != PROTOCOL_VERSION {
        return Err(PreviewError::WorkerProtocol(
            "unsupported request version".to_string(),
        ));
    }
    header.options.validate()?;
    let mut input_length = [0_u8; 8];
    reader.read_exact(&mut input_length)?;
    let input_length = u64::from_le_bytes(input_length);
    if input_length > header.options.max_input_bytes as u64 {
        return Err(PreviewError::InputTooLarge {
            limit: header.options.max_input_bytes,
        });
    }
    let input_length = usize::try_from(input_length)
        .map_err(|_| PreviewError::WorkerProtocol("input length is too large".to_string()))?;
    let mut input = vec![0_u8; input_length];
    reader.read_exact(&mut input)?;
    let mut trailing = [0_u8; 1];
    if reader.read(&mut trailing)? != 0 {
        return Err(PreviewError::WorkerProtocol(
            "trailing request bytes".to_string(),
        ));
    }
    Ok((header.kind, header.page, header.options, input))
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn hard_timeout_kills_and_reaps_the_child() {
        let mut child = Command::new("sleep")
            .arg("30")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let started = Instant::now();
        let result = wait_for_child(&mut child, Duration::from_millis(20));
        assert!(matches!(result, Err(PreviewError::WorkerTimeout)));
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(child.try_wait().unwrap().is_some());
    }
}
