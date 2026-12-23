use crate::renderer::Renderer;
use crate::{Preview, PreviewError, PreviewKind, PreviewOptions};
use bincode::Options as _;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
#[cfg(target_os = "linux")]
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use syntax_highlight::Language;

const PROTOCOL_VERSION: u32 = 4;
const MAX_HEADER_BYTES: usize = 4096;

#[derive(Debug, Serialize, Deserialize)]
struct WorkerHeader {
    version: u32,
    kind: PreviewKind,
    language: Option<Language>,
    page: u32,
    options: PreviewOptions,
}

#[derive(Debug, Serialize, Deserialize)]
struct WorkerResponse {
    result: Result<Preview, String>,
}

struct WorkerRequest {
    kind: PreviewKind,
    language: Option<Language>,
    page: u32,
    options: PreviewOptions,
    input: Vec<u8>,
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

#[derive(Debug, Clone, Default)]
pub struct RenderCancellation {
    cancelled: Arc<AtomicBool>,
}

impl RenderCancellation {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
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
        self.render_page_cancellable(kind, bytes, page, options, &RenderCancellation::default())
    }

    fn render_page_with_language(
        &self,
        kind: PreviewKind,
        bytes: &[u8],
        page: u32,
        options: &PreviewOptions,
        language: Option<Language>,
    ) -> Result<Preview, PreviewError> {
        self.render_page_cancellable_with_language(
            kind,
            bytes,
            page,
            options,
            &RenderCancellation::default(),
            language,
        )
    }
}

impl ProcessRenderer {
    pub fn render_page_cancellable(
        &self,
        kind: PreviewKind,
        bytes: &[u8],
        page: u32,
        options: &PreviewOptions,
        cancellation: &RenderCancellation,
    ) -> Result<Preview, PreviewError> {
        self.render_page_cancellable_with_language(kind, bytes, page, options, cancellation, None)
    }

    pub(crate) fn render_page_cancellable_with_language(
        &self,
        kind: PreviewKind,
        bytes: &[u8],
        page: u32,
        options: &PreviewOptions,
        cancellation: &RenderCancellation,
        language: Option<Language>,
    ) -> Result<Preview, PreviewError> {
        if cancellation.is_cancelled() {
            return Err(PreviewError::Cancelled);
        }
        options.validate()?;
        validate_language(kind, language)?;
        if bytes.len() > options.max_input_bytes {
            return Err(PreviewError::InputTooLarge {
                limit: options.max_input_bytes,
            });
        }
        let header = WorkerHeader {
            version: PROTOCOL_VERSION,
            kind,
            language,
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
        let arguments = worker_arguments(options, kind, None);
        let SpawnedWorker {
            mut child,
            mut stdin,
            stdout,
        } = spawn_worker(&self.worker_path, &arguments, options)?;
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
            let wait_result =
                wait_for_child(&mut child, options.worker_timeout, Some(cancellation));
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

enum WorkerChild {
    #[cfg(target_os = "linux")]
    Standard(Child),
    #[cfg(target_os = "windows")]
    Windows(crate::windows_sandbox::WindowsChild),
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    Unsupported,
}

impl WorkerChild {
    fn try_wait(&mut self) -> Result<Option<ExitStatus>, PreviewError> {
        match self {
            #[cfg(target_os = "linux")]
            Self::Standard(child) => Ok(child.try_wait()?),
            #[cfg(target_os = "windows")]
            Self::Windows(child) => child.try_wait(),
            #[cfg(not(any(target_os = "linux", target_os = "windows")))]
            Self::Unsupported => Err(unsupported_sandbox()),
        }
    }

    fn kill(&mut self) -> Result<(), PreviewError> {
        match self {
            #[cfg(target_os = "linux")]
            Self::Standard(child) => Ok(child.kill()?),
            #[cfg(target_os = "windows")]
            Self::Windows(child) => child.kill(),
            #[cfg(not(any(target_os = "linux", target_os = "windows")))]
            Self::Unsupported => Err(unsupported_sandbox()),
        }
    }

    fn wait(&mut self) -> Result<ExitStatus, PreviewError> {
        match self {
            #[cfg(target_os = "linux")]
            Self::Standard(child) => Ok(child.wait()?),
            #[cfg(target_os = "windows")]
            Self::Windows(child) => child.wait(),
            #[cfg(not(any(target_os = "linux", target_os = "windows")))]
            Self::Unsupported => Err(unsupported_sandbox()),
        }
    }
}

struct SpawnedWorker {
    child: WorkerChild,
    stdin: Box<dyn Write + Send>,
    stdout: Box<dyn Read + Send>,
}

fn spawn_worker(
    worker_path: &Path,
    arguments: &[String],
    _options: &PreviewOptions,
) -> Result<SpawnedWorker, PreviewError> {
    #[cfg(target_os = "linux")]
    {
        spawn_linux_worker(worker_path, arguments)
    }
    #[cfg(target_os = "windows")]
    {
        spawn_windows_worker(worker_path, arguments, _options)
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (worker_path, arguments, _options);
        Err(unsupported_sandbox())
    }
}

#[cfg(target_os = "linux")]
fn spawn_linux_worker(
    worker_path: &Path,
    arguments: &[String],
) -> Result<SpawnedWorker, PreviewError> {
    let mut child = Command::new(worker_path)
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| PreviewError::WorkerProtocol("worker stdin was not captured".to_string()))?;
    let stdout = child.stdout.take().ok_or_else(|| {
        PreviewError::WorkerProtocol("worker stdout was not captured".to_string())
    })?;
    Ok(SpawnedWorker {
        child: WorkerChild::Standard(child),
        stdin: Box::new(stdin),
        stdout: Box::new(stdout),
    })
}

#[cfg(target_os = "windows")]
fn spawn_windows_worker(
    worker_path: &Path,
    arguments: &[String],
    options: &PreviewOptions,
) -> Result<SpawnedWorker, PreviewError> {
    let spawned = crate::windows_sandbox::spawn(
        worker_path,
        arguments,
        options.max_worker_memory_bytes,
        options.worker_cpu_seconds,
    )?;
    Ok(SpawnedWorker {
        child: WorkerChild::Windows(spawned.child),
        stdin: Box::new(spawned.stdin),
        stdout: Box::new(spawned.stdout),
    })
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn unsupported_sandbox() -> PreviewError {
    PreviewError::SandboxUnavailable(
        "this target has no Preview worker sandbox backend".to_string(),
    )
}

fn wait_for_child(
    child: &mut WorkerChild,
    timeout: Duration,
    cancellation: Option<&RenderCancellation>,
) -> Result<ExitStatus, PreviewError> {
    let start = Instant::now();
    loop {
        if cancellation.is_some_and(RenderCancellation::is_cancelled) {
            child.kill()?;
            let _ = child.wait();
            return Err(PreviewError::Cancelled);
        }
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

struct WorkerArgs {
    memory_bytes: u64,
    cpu_seconds: u64,
    self_test: bool,
    network_target: Option<SocketAddr>,
    file_target: Option<PathBuf>,
    svg_fonts: bool,
}

pub fn worker_main() -> i32 {
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    if arguments.len() == 1 && arguments[0] == "--parent-self-test" {
        return match parent_self_test() {
            Ok(()) => {
                println!("Preview sandbox parent self-test passed");
                0
            }
            Err(error) => {
                eprintln!("Preview sandbox parent self-test failed: {error}");
                4
            }
        };
    }
    #[cfg(target_os = "windows")]
    if arguments.len() == 1 && arguments[0] == "--remove-profile" {
        return match crate::windows_sandbox::remove_profile() {
            Ok(()) => 0,
            Err(error) => {
                eprintln!("{error}");
                1
            }
        };
    }
    let arguments = match parse_args(&arguments) {
        Ok(arguments) => arguments,
        Err(error) => {
            eprintln!("{error}");
            return 2;
        }
    };
    if let Err(error) = crate::sandbox::initialize(
        arguments.memory_bytes,
        arguments.cpu_seconds,
        arguments.svg_fonts,
    ) {
        if arguments.self_test {
            println!("sandbox initialization failed: {error}");
        } else {
            eprintln!("{error}");
        }
        return 3;
    }
    if arguments.self_test {
        return match crate::sandbox::self_test(
            arguments.memory_bytes,
            arguments.cpu_seconds,
            arguments.network_target,
        )
        .and_then(|()| check_file_denied(arguments.file_target.as_deref()))
        {
            Ok(()) => {
                println!("sandbox self-test passed");
                0
            }
            Err(error) => {
                println!("sandbox self-test failed: {error}");
                4
            }
        };
    }
    match run_worker(arguments.svg_fonts) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("{error}");
            1
        }
    }
}

fn parse_args(arguments: &[String]) -> Result<WorkerArgs, String> {
    let mut memory = None;
    let mut cpu = None;
    let mut self_test = false;
    let mut network_target = None;
    let mut file_target = None;
    let mut svg_fonts = false;
    let mut arguments = arguments.iter();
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
            "--svg-fonts" => svg_fonts = true,
            "--network-target" => {
                let value = arguments
                    .next()
                    .ok_or_else(|| "missing network target".to_string())?;
                network_target = Some(
                    value
                        .parse::<SocketAddr>()
                        .map_err(|_| "invalid network target".to_string())?,
                );
            }
            "--file-target" => {
                let value = arguments
                    .next()
                    .ok_or_else(|| "missing file target".to_string())?;
                file_target = Some(PathBuf::from(value));
            }
            _ => return Err(format!("unknown argument: {argument}")),
        }
    }
    Ok(WorkerArgs {
        memory_bytes: memory.ok_or_else(|| "missing memory limit".to_string())?,
        cpu_seconds: cpu.ok_or_else(|| "missing CPU limit".to_string())?,
        self_test,
        network_target,
        file_target,
        svg_fonts,
    })
}

fn worker_arguments(
    options: &PreviewOptions,
    kind: PreviewKind,
    network_target: Option<SocketAddr>,
) -> Vec<String> {
    let mut arguments = vec![
        "--memory-limit".to_string(),
        options.max_worker_memory_bytes.to_string(),
        "--cpu-seconds".to_string(),
        options.worker_cpu_seconds.to_string(),
    ];
    if kind == PreviewKind::Svg {
        arguments.push("--svg-fonts".to_string());
    }
    if let Some(target) = network_target {
        arguments.push("--self-test".to_string());
        arguments.push("--network-target".to_string());
        arguments.push(target.to_string());
    }
    arguments
}

fn parent_self_test() -> Result<(), PreviewError> {
    let options = PreviewOptions::default();
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    listener.set_nonblocking(true)?;
    let target = listener.local_addr()?;
    let mut arguments = worker_arguments(&options, PreviewKind::Text, Some(target));
    let private_file = PrivateFile::create()?;
    arguments.push("--file-target".to_string());
    arguments.push(private_file.0.to_string_lossy().into_owned());
    let worker_path = std::env::current_exe()?;
    let SpawnedWorker {
        mut child,
        stdin,
        stdout,
    } = spawn_worker(&worker_path, &arguments, &options)?;
    drop(stdin);
    let status = wait_for_child(&mut child, options.worker_timeout, None)?;
    let mut output = Vec::new();
    stdout.take(4097).read_to_end(&mut output)?;
    if output.len() > 4096 {
        return Err(PreviewError::SandboxUnavailable(
            "self-test output exceeded 4096 bytes".to_string(),
        ));
    }
    if !status.success() {
        return Err(PreviewError::SandboxUnavailable(format!(
            "worker self-test failed with {status}: {}",
            String::from_utf8_lossy(&output).trim()
        )));
    }
    match listener.accept() {
        Ok(_) => {
            return Err(PreviewError::SandboxUnavailable(
                "worker connected to the parent loopback listener".to_string(),
            ));
        }
        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
        Err(error) => return Err(error.into()),
    }
    let preview =
        ProcessRenderer::new(worker_path).render(PreviewKind::Text, b"sandbox smoke", &options)?;
    match preview {
        Preview::Text(text) if text.text == "sandbox smoke" => Ok(()),
        _ => Err(PreviewError::WorkerProtocol(
            "worker returned the wrong self-test response".to_string(),
        )),
    }
}

/// An ordinary file of the user's, which the worker must not be able to read.
struct PrivateFile(PathBuf);

impl PrivateFile {
    fn create() -> Result<Self, PreviewError> {
        let path =
            std::env::temp_dir().join(format!("preview-self-test-{}.txt", std::process::id()));
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        Ok(Self(path))
    }
}

impl Drop for PrivateFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn check_file_denied(path: Option<&Path>) -> Result<(), PreviewError> {
    let Some(path) = path else { return Ok(()) };
    match std::fs::File::open(path) {
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => Ok(()),
        Err(error) => Err(PreviewError::SandboxUnavailable(format!(
            "file read failed for the wrong reason: {error}"
        ))),
        Ok(_) => Err(PreviewError::SandboxUnavailable(
            "worker read a user file after lockdown".to_string(),
        )),
    }
}

fn validate_language(kind: PreviewKind, language: Option<Language>) -> Result<(), PreviewError> {
    let valid = match kind {
        PreviewKind::Code => language != Some(Language::Markdown),
        PreviewKind::Markdown => language.is_none_or(|language| language == Language::Markdown),
        _ => language.is_none(),
    };
    if valid {
        Ok(())
    } else {
        Err(PreviewError::WorkerProtocol(
            "worker language does not match the request kind".to_string(),
        ))
    }
}

fn validate_font_mode(kind: PreviewKind, svg_fonts: bool) -> Result<(), PreviewError> {
    if (kind == PreviewKind::Svg) != svg_fonts {
        return Err(PreviewError::WorkerProtocol(
            "worker font mode does not match the request kind".to_string(),
        ));
    }
    Ok(())
}

fn run_worker(svg_fonts: bool) -> Result<(), PreviewError> {
    let stdin = std::io::stdin();
    let mut stdin = stdin.lock();
    let WorkerRequest {
        kind,
        language,
        page,
        options,
        input,
    } = read_request(&mut stdin)?;
    validate_font_mode(kind, svg_fonts)?;
    validate_language(kind, language)?;
    let response = WorkerResponse {
        result: crate::preview_bytes_page_with_language(kind, &input, page, &options, language)
            .map_err(|error| error.to_string()),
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

fn read_request(reader: &mut impl Read) -> Result<WorkerRequest, PreviewError> {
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
    validate_language(header.kind, header.language)?;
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
    Ok(WorkerRequest {
        kind: header.kind,
        language: header.language,
        page: header.page,
        options: header.options,
        input,
    })
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn hard_timeout_kills_and_reaps_the_child() {
        let child = Command::new("sleep")
            .arg("30")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut child = WorkerChild::Standard(child);
        let started = Instant::now();
        let result = wait_for_child(&mut child, Duration::from_millis(20), None);
        assert!(matches!(result, Err(PreviewError::WorkerTimeout)));
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(child.try_wait().unwrap().is_some());
    }

    #[test]
    fn cancellation_kills_and_reaps_the_child() {
        let child = Command::new("sleep")
            .arg("30")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut child = WorkerChild::Standard(child);
        let cancellation = RenderCancellation::default();
        let trigger = cancellation.clone();
        let thread = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            trigger.cancel();
        });
        let started = Instant::now();
        let result = wait_for_child(&mut child, Duration::from_secs(5), Some(&cancellation));
        thread.join().unwrap();
        assert!(matches!(result, Err(PreviewError::Cancelled)));
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(child.try_wait().unwrap().is_some());
    }
}

#[cfg(test)]
mod argument_tests {
    use super::*;

    #[test]
    fn svg_font_flag_is_only_added_for_svg() {
        let options = PreviewOptions::default();
        assert!(!worker_arguments(&options, PreviewKind::Text, None)
            .iter()
            .any(|argument| argument == "--svg-fonts"));
        assert!(worker_arguments(&options, PreviewKind::Svg, None)
            .iter()
            .any(|argument| argument == "--svg-fonts"));
        let arguments = worker_arguments(&options, PreviewKind::Svg, None);
        assert!(parse_args(&arguments).unwrap().svg_fonts);
    }

    #[test]
    fn request_kind_must_match_font_mode() {
        assert!(validate_font_mode(PreviewKind::Svg, true).is_ok());
        assert!(validate_font_mode(PreviewKind::Text, false).is_ok());
        assert!(validate_font_mode(PreviewKind::Svg, false).is_err());
        assert!(validate_font_mode(PreviewKind::Text, true).is_err());
    }

    #[test]
    fn request_kind_must_match_language() {
        assert!(validate_language(PreviewKind::Code, Some(Language::Rust)).is_ok());
        assert!(validate_language(PreviewKind::Code, None).is_ok());
        assert!(validate_language(PreviewKind::Markdown, Some(Language::Markdown)).is_ok());
        assert!(validate_language(PreviewKind::Code, Some(Language::Markdown)).is_err());
        assert!(validate_language(PreviewKind::Markdown, Some(Language::Rust)).is_err());
        assert!(validate_language(PreviewKind::Text, Some(Language::Rust)).is_err());
    }
}
