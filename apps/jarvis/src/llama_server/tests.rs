use std::{
    fs,
    sync::atomic::{AtomicU64, Ordering},
};

use serde_json::json;

use super::*;
use crate::{
    context::ContextMessage,
    input::Language,
    model::ModelRole,
    tool::{PermissionLevel, ToolDefinition},
};

#[derive(Default)]
struct FakeProcessState {
    launches: Vec<LaunchSpec>,
    kills: usize,
    exit_code: Option<i32>,
    pid: Option<u32>,
}

struct FakeProcessBackend {
    state: Arc<Mutex<FakeProcessState>>,
}

impl ProcessBackend for FakeProcessBackend {
    fn spawn(
        &mut self,
        launch: &LaunchSpec,
        _logs: DiagnosticLog,
        _secret: &str,
    ) -> Result<Box<dyn ChildProcess>> {
        let mut state = self.state.lock().expect("process state");
        state.launches.push(launch.clone());
        // A fresh child is running even if a previous one was killed.
        state.exit_code = None;
        drop(state);
        Ok(Box::new(FakeChild {
            state: Arc::clone(&self.state),
        }))
    }
}

struct FakeChild {
    state: Arc<Mutex<FakeProcessState>>,
}

impl ChildProcess for FakeChild {
    fn id(&self) -> u32 {
        self.state
            .lock()
            .expect("process state")
            .pid
            .unwrap_or_else(std::process::id)
    }

    fn try_wait(&mut self) -> std::io::Result<Option<i32>> {
        Ok(self.state.lock().expect("process state").exit_code)
    }

    fn kill(&mut self) -> std::io::Result<()> {
        let mut state = self.state.lock().expect("process state");
        state.kills += 1;
        state.exit_code = Some(0);
        Ok(())
    }
}

#[derive(Clone, Debug)]
struct RecordedRequest {
    method: String,
    path: String,
    body: Option<Value>,
}

#[derive(Default)]
struct FakeHttpState {
    requests: Vec<RecordedRequest>,
    responses: VecDeque<Result<HttpResponse>>,
    api_keys: Vec<String>,
}

struct FakeHttpFactory {
    state: Arc<Mutex<FakeHttpState>>,
}

impl HttpFactory for FakeHttpFactory {
    fn connect(
        &self,
        _host: IpAddr,
        _port: u16,
        api_key: String,
        _timeout: Duration,
    ) -> Result<Box<dyn HttpTransport>> {
        self.state
            .lock()
            .expect("http state")
            .api_keys
            .push(api_key);
        Ok(Box::new(FakeHttp {
            state: Arc::clone(&self.state),
        }))
    }
}

struct FakeHttp {
    state: Arc<Mutex<FakeHttpState>>,
}

impl HttpTransport for FakeHttp {
    fn request(
        &mut self,
        method: &str,
        path: &str,
        body: Option<&Value>,
        _cancel: &CancelToken,
    ) -> Result<HttpResponse> {
        let mut state = self.state.lock().expect("http state");
        state.requests.push(RecordedRequest {
            method: method.to_string(),
            path: path.to_string(),
            body: body.cloned(),
        });
        state.responses.pop_front().unwrap_or_else(|| {
            Err(CoreError::Internal(
                "No fake HTTP response remains".to_string(),
            ))
        })
    }
}

struct TempKey {
    path: PathBuf,
}

impl TempKey {
    fn new(contents: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("jarvis-core-test-key-{}-{id}", std::process::id()));
        fs::write(&path, contents).expect("write test key");
        Self { path }
    }
}

impl Drop for TempKey {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

struct Fixture {
    provider: LlamaServerProvider,
    process: Arc<Mutex<FakeProcessState>>,
    http: Arc<Mutex<FakeHttpState>>,
    config: LlamaServerConfig,
    _key: TempKey,
}

fn make_fixture(responses: Vec<Result<HttpResponse>>) -> Fixture {
    fixture_with_key(responses, &"a".repeat(64), None)
}

fn fixture_with_key(responses: Vec<Result<HttpResponse>>, key: &str, pid: Option<u32>) -> Fixture {
    let key_file = TempKey::new(key);
    let config = LlamaServerConfig {
        server_binary: std::env::temp_dir().join("llama-server"),
        model_path: std::env::temp_dir().join("model.gguf"),
        api_key_file: key_file.path.clone(),
        host: IpAddr::V4(Ipv4Addr::LOCALHOST),
        port: 19331,
        device: LlamaDevice::Cpu,
        threads: Some(4),
        load_timeout: Duration::from_millis(100),
        request_timeout: Duration::from_millis(100),
        shutdown_timeout: Duration::from_millis(100),
        retry_interval: Duration::from_millis(1),
        max_output_tokens: 128,
    };
    let process = Arc::new(Mutex::new(FakeProcessState {
        pid,
        ..FakeProcessState::default()
    }));
    let http = Arc::new(Mutex::new(FakeHttpState {
        responses: responses.into(),
        ..FakeHttpState::default()
    }));
    let provider = LlamaServerProvider::with_backends(
        config.clone(),
        Box::new(FakeProcessBackend {
            state: Arc::clone(&process),
        }),
        Box::new(FakeHttpFactory {
            state: Arc::clone(&http),
        }),
    );
    Fixture {
        provider,
        process,
        http,
        config,
        _key: key_file,
    }
}

fn spec() -> ModelSpec {
    ModelSpec {
        id: "local-test".to_string(),
        role: ModelRole::Core,
        estimated_private_bytes: 512 * 1024 * 1024,
        estimated_dedicated_vram_bytes: 0,
        estimated_shared_vram_bytes: 0,
        context_tokens: 4096,
    }
}

fn response(status: u16, value: Value) -> Result<HttpResponse> {
    Ok(HttpResponse {
        status,
        body: serde_json::to_vec(&value).expect("response JSON"),
    })
}

fn health() -> Result<HttpResponse> {
    response(200, json!({"status": "ok"}))
}

fn props(config: &LlamaServerConfig) -> Result<HttpResponse> {
    response(
        200,
        json!({
            "default_generation_settings": {"n_ctx": 4096},
            "total_slots": 1,
            "model_path": config.model_path,
            "build_info": "test-build",
            "is_sleeping": false
        }),
    )
}

fn completion(content: &str) -> Result<HttpResponse> {
    response(
        200,
        json!({
            "choices": [{
                "message": {"role": "assistant", "content": content},
                "finish_reason": "stop"
            }],
            "timings": {
                "prompt_n": 10,
                "cache_n": 5,
                "predicted_n": 7,
                "predicted_per_second": 42.5
            }
        }),
    )
}

fn metrics() -> Result<HttpResponse> {
    Ok(HttpResponse {
        status: 200,
        body: b"llamacpp:prompt_tokens_total 15\nllamacpp:tokens_predicted_total 7\nllamacpp:predicted_tokens_seconds 42.5\n".to_vec(),
    })
}

fn ready(config: &LlamaServerConfig) -> Vec<Result<HttpResponse>> {
    vec![health(), props(config)]
}

fn request() -> ModelRequest {
    ModelRequest {
        system_prompt: "Return one safe intent.".to_string(),
        input: "hello there".to_string(),
        language: Language::English,
        context: vec![ContextMessage {
            role: MessageRole::Assistant,
            text: "Earlier answer".to_string(),
            language: Language::English,
        }],
        tools: vec![ToolDefinition {
            name: "search".to_string(),
            description: "Search approved content".to_string(),
            permission: PermissionLevel::Read,
            confirmation: ConfirmationRequirement::Never,
            parameters: json!({"type": "object"}),
        }],
        max_output_bytes: 4096,
    }
}

#[test]
fn lifecycle_and_completion_capture_real_telemetry_fields() {
    let key = "a".repeat(64);
    let key_file = TempKey::new(&key);
    let config = LlamaServerConfig {
        server_binary: std::env::temp_dir().join("llama-server"),
        model_path: std::env::temp_dir().join("model.gguf"),
        api_key_file: key_file.path.clone(),
        host: IpAddr::V4(Ipv4Addr::LOCALHOST),
        port: 19331,
        device: LlamaDevice::Cpu,
        threads: Some(4),
        load_timeout: Duration::from_millis(100),
        request_timeout: Duration::from_millis(100),
        shutdown_timeout: Duration::from_millis(100),
        retry_interval: Duration::from_millis(1),
        max_output_tokens: 128,
    };
    let mut responses = ready(&config);
    responses.push(completion("{\"type\":\"response\",\"text\":\"Hello\"}"));
    responses.push(metrics());
    drop(key_file);
    let mut fixture = make_fixture(responses);
    let cancel = CancelToken::new();
    fixture.provider.load(&spec(), &cancel).expect("load");
    assert!(fixture.provider.is_loaded());
    assert_eq!(fixture.provider.server_build(), Some("test-build"));
    assert!(fixture.provider.telemetry().load_duration > Duration::ZERO);
    {
        let process = fixture.process.lock().expect("process state");
        let launch = &process.launches[0];
        assert!(launch
            .args
            .windows(2)
            .any(|args| args == ["--device", "none"]));
        assert!(launch
            .args
            .windows(2)
            .any(|args| args == ["--gpu-layers", "0"]));
        assert!(launch.args.iter().any(|arg| arg == "--no-webui"));
        assert!(launch.args.iter().any(|arg| arg == "--metrics"));
        assert!(!launch.args.iter().any(|arg| arg == "--tools"));
        assert!(!launch.args.iter().any(|arg| arg.contains(&key)));
    }
    let raw = fixture
        .provider
        .complete(&request(), &cancel)
        .expect("completion");
    assert_eq!(raw, "{\"type\":\"response\",\"text\":\"Hello\"}");
    let telemetry = fixture.provider.telemetry();
    assert_eq!(telemetry.total_requests, 1);
    assert_eq!(telemetry.total_prompt_tokens, 15);
    assert_eq!(telemetry.total_predicted_tokens, 7);
    assert_eq!(telemetry.last_context_tokens, 22);
    assert_eq!(telemetry.last_predicted_tokens_per_second, 42.5);
    assert!(fixture.provider.usage().reporting_complete);
    assert!(fixture.provider.usage().private_bytes > 0);
    #[cfg(target_os = "linux")]
    {
        let usage = fixture.provider.usage();
        let resident = telemetry.resident_bytes.expect("resident telemetry");
        assert!(usage.shared_bytes > 0, "file-backed pages are shared");
        assert!(
            usage.private_bytes < resident,
            "private memory must not be the whole RSS"
        );
    }
    assert_eq!(
        fixture.provider.metrics()["llamacpp:tokens_predicted_total"],
        7.0
    );
    {
        let http = fixture.http.lock().expect("http state");
        assert_eq!(http.api_keys, vec![key]);
        let completion = http
            .requests
            .iter()
            .find(|request| request.path == "/v1/chat/completions")
            .expect("completion request");
        assert_eq!(completion.method, "POST");
        let body = completion.body.as_ref().expect("request body");
        assert_eq!(body["stream"], false);
        assert_eq!(
            body["response_format"]["json_schema"]["name"],
            "jarvis_intent"
        );
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][1]["role"], "assistant");
        assert_eq!(body["messages"][2]["role"], "user");
        assert!(body["messages"][0]["content"]
            .as_str()
            .expect("system prompt")
            .contains("confirmation_required"));
    }
    fixture.provider.unload(&cancel).expect("unload");
    assert!(!fixture.provider.is_loaded());
    assert_eq!(fixture.process.lock().expect("process state").kills, 1);
    assert_eq!(fixture.provider.usage().private_bytes, 0);
}

#[test]
fn readiness_retries_loading_response() {
    let key = TempKey::new(&"a".repeat(64));
    let config = LlamaServerConfig::new(
        std::env::temp_dir().join("llama-server"),
        std::env::temp_dir().join("model.gguf"),
        key.path.clone(),
        19331,
    );
    drop(key);
    let mut fixture = make_fixture(vec![
        response(503, json!({"error": "loading"})),
        health(),
        props(&config),
    ]);
    fixture
        .provider
        .load(&spec(), &CancelToken::new())
        .expect("load after retry");
    let http = fixture.http.lock().expect("http state");
    assert_eq!(
        http.requests
            .iter()
            .filter(|request| request.path == "/health")
            .count(),
        2
    );
}

#[test]
fn rejects_non_loopback_and_unmeasured_gpu_before_spawn() {
    let mut non_loopback = make_fixture(Vec::new());
    non_loopback.config.host = IpAddr::V4(Ipv4Addr::UNSPECIFIED);
    non_loopback.provider.config.host = IpAddr::V4(Ipv4Addr::UNSPECIFIED);
    let error = non_loopback
        .provider
        .load(&spec(), &CancelToken::new())
        .expect_err("non-loopback must fail");
    assert!(matches!(error, CoreError::InvalidInput(_)));
    assert!(non_loopback
        .process
        .lock()
        .expect("process state")
        .launches
        .is_empty());

    let mut gpu = make_fixture(Vec::new());
    gpu.provider.config.device = LlamaDevice::Auto;
    let error = gpu
        .provider
        .load(&spec(), &CancelToken::new())
        .expect_err("unmeasured GPU must fail");
    assert!(matches!(error, CoreError::ModelUnavailable(_)));
    assert!(gpu
        .process
        .lock()
        .expect("process state")
        .launches
        .is_empty());
}

#[test]
fn rejects_weak_key_before_spawn() {
    let mut fixture = fixture_with_key(Vec::new(), "short", None);
    let error = fixture
        .provider
        .load(&spec(), &CancelToken::new())
        .expect_err("short key must fail");
    assert!(matches!(error, CoreError::InvalidInput(_)));
    assert!(fixture
        .process
        .lock()
        .expect("process state")
        .launches
        .is_empty());
}

#[test]
fn wrong_model_is_refused_and_child_is_killed() {
    let key = TempKey::new(&"a".repeat(64));
    let config = LlamaServerConfig::new(
        std::env::temp_dir().join("llama-server"),
        std::env::temp_dir().join("model.gguf"),
        key.path.clone(),
        19331,
    );
    drop(key);
    let mut fixture = make_fixture(vec![
        health(),
        response(
            200,
            json!({
                "default_generation_settings": {"n_ctx": 4096},
                "total_slots": 1,
                "model_path": "/different/model.gguf",
                "is_sleeping": false
            }),
        ),
    ]);
    let error = fixture
        .provider
        .load(&spec(), &CancelToken::new())
        .expect_err("wrong model must fail");
    assert!(matches!(error, CoreError::ModelUnavailable(_)));
    assert!(!fixture.provider.is_loaded());
    assert_eq!(fixture.process.lock().expect("process state").kills, 1);
    assert_eq!(config.port, 19331);
}

#[test]
fn incomplete_memory_telemetry_fails_closed() {
    let key = TempKey::new(&"a".repeat(64));
    let config = LlamaServerConfig::new(
        std::env::temp_dir().join("llama-server"),
        std::env::temp_dir().join("model.gguf"),
        key.path.clone(),
        19331,
    );
    drop(key);
    let responses = ready(&config);
    let mut fixture = fixture_with_key(responses, &"a".repeat(64), Some(u32::MAX));
    let error = fixture
        .provider
        .load(&spec(), &CancelToken::new())
        .expect_err("missing memory telemetry must fail");
    assert!(matches!(error, CoreError::ResourceExceeded(_)));
    assert_eq!(fixture.process.lock().expect("process state").kills, 1);
}

#[test]
fn abnormal_finish_and_native_tool_calls_are_rejected() {
    for completion_response in [
        response(
            200,
            json!({
                "choices": [{
                    "message": {"content": "{\"type\":\"noop\",\"text\":\"done\"}"},
                    "finish_reason": "length"
                }],
                "timings": {"prompt_n": 1, "cache_n": 0, "predicted_n": 1, "predicted_per_second": 1.0}
            }),
        ),
        response(
            200,
            json!({
                "choices": [{
                    "message": {
                        "content": "{\"type\":\"noop\",\"text\":\"done\"}",
                        "tool_calls": [{"function": {"name": "shell"}}]
                    },
                    "finish_reason": "stop"
                }],
                "timings": {"prompt_n": 1, "cache_n": 0, "predicted_n": 1, "predicted_per_second": 1.0}
            }),
        ),
    ] {
        let key = TempKey::new(&"a".repeat(64));
        let config = LlamaServerConfig::new(
            std::env::temp_dir().join("llama-server"),
            std::env::temp_dir().join("model.gguf"),
            key.path.clone(),
            19331,
        );
        drop(key);
        let mut responses = ready(&config);
        responses.push(completion_response);
        let mut fixture = make_fixture(responses);
        fixture
            .provider
            .load(&spec(), &CancelToken::new())
            .expect("load");
        let error = fixture
            .provider
            .complete(&request(), &CancelToken::new())
            .expect_err("unsafe completion must fail");
        assert!(matches!(error, CoreError::InvalidModelOutput(_)));
        assert!(!fixture.provider.is_loaded());
        assert_eq!(fixture.process.lock().expect("process state").kills, 1);
    }
}

#[test]
fn missing_metrics_and_cancellation_are_visible() {
    let key = TempKey::new(&"a".repeat(64));
    let config = LlamaServerConfig::new(
        std::env::temp_dir().join("llama-server"),
        std::env::temp_dir().join("model.gguf"),
        key.path.clone(),
        19331,
    );
    drop(key);
    let mut responses = ready(&config);
    responses.push(completion("{\"type\":\"noop\",\"text\":\"done\"}"));
    responses.push(Ok(HttpResponse {
        status: 200,
        body: b"llamacpp:requests_processing 0\n".to_vec(),
    }));
    let mut fixture = make_fixture(responses);
    fixture
        .provider
        .load(&spec(), &CancelToken::new())
        .expect("load");
    let error = fixture
        .provider
        .complete(&request(), &CancelToken::new())
        .expect_err("missing metrics must fail");
    assert!(matches!(error, CoreError::InvalidModelOutput(_)));
    assert!(!fixture.provider.is_loaded());
    assert_eq!(fixture.process.lock().expect("process state").kills, 1);

    let key = TempKey::new(&"a".repeat(64));
    let config = LlamaServerConfig::new(
        std::env::temp_dir().join("llama-server"),
        std::env::temp_dir().join("model.gguf"),
        key.path.clone(),
        19331,
    );
    drop(key);
    let mut responses = ready(&config);
    responses.push(Err(CoreError::Cancelled));
    let mut fixture = make_fixture(responses);
    fixture
        .provider
        .load(&spec(), &CancelToken::new())
        .expect("load");
    let error = fixture
        .provider
        .complete(&request(), &CancelToken::new())
        .expect_err("cancellation must propagate");
    assert_eq!(error, CoreError::Cancelled);
    assert!(!fixture.provider.is_loaded());
    assert_eq!(fixture.process.lock().expect("process state").kills, 1);
}

#[test]
fn http_parser_handles_content_length_and_chunked_bodies() {
    let content_length = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}";
    let parsed = parse_http_response(content_length, false)
        .expect("parse")
        .expect("complete response");
    assert_eq!(parsed.status, 200);
    assert_eq!(parsed.body, b"{}");

    let chunked =
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\n{\r\n1\r\n}\r\n0\r\n\r\n";
    let parsed = parse_http_response(chunked, false)
        .expect("parse")
        .expect("complete response");
    assert_eq!(parsed.body, b"{}");
    assert!(
        parse_http_response(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{", false)
            .expect("parse")
            .is_none()
    );
}

#[test]
fn diagnostic_log_redacts_secrets_and_stays_bounded() {
    let log = DiagnosticLog::default();
    let secret = "super-secret-key";
    for index in 0..100 {
        log.push(&format!("line {index} {secret}"), secret);
    }
    let rendered = log.render();
    assert!(!rendered.contains(secret));
    assert!(rendered.contains("<redacted>"));
    assert!(rendered.len() <= MAX_LOG_BYTES + 100);
}

#[test]
fn tcp_transport_authenticates_and_parses_loopback_response() {
    let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind test server");
    let address = listener.local_addr().expect("test server address");
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let mut reader = BufReader::new(stream.try_clone().expect("clone stream"));
        let mut request_line = String::new();
        reader.read_line(&mut request_line).expect("request line");
        let mut headers = Vec::new();
        let mut content_length = 0;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).expect("header");
            if line == "\r\n" {
                break;
            }
            if line.to_ascii_lowercase().starts_with("content-length:") {
                content_length = line
                    .split_once(':')
                    .and_then(|(_, value)| value.trim().parse::<usize>().ok())
                    .expect("content length");
            }
            headers.push(line);
        }
        let mut body = vec![0; content_length];
        reader.read_exact(&mut body).expect("request body");
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}")
            .expect("response");
        (request_line, headers, body)
    });
    let mut transport = TcpHttpTransport {
        address,
        api_key: "test-secret".to_string(),
        timeout: Duration::from_secs(1),
    };
    let response = transport
        .request(
            "POST",
            "/v1/chat/completions",
            Some(&json!({"x": 1})),
            &CancelToken::new(),
        )
        .expect("HTTP response");
    assert_eq!(response.status, 200);
    assert_eq!(response.body, b"{}");
    let (request_line, headers, body) = server.join().expect("server thread");
    assert_eq!(request_line, "POST /v1/chat/completions HTTP/1.1\r\n");
    assert!(headers
        .iter()
        .any(|header| header.eq_ignore_ascii_case("authorization: Bearer test-secret\r\n")));
    assert_eq!(
        serde_json::from_slice::<Value>(&body).expect("request JSON"),
        json!({"x": 1})
    );
}

#[test]
fn tcp_factory_rejects_non_loopback_without_connecting() {
    let result = TcpHttpFactory.connect(
        IpAddr::V4(Ipv4Addr::UNSPECIFIED),
        9931,
        "test-secret".to_string(),
        Duration::from_secs(1),
    );
    assert!(matches!(result.err(), Some(CoreError::InvalidInput(_))));
}

fn loaded_fixture(completion_response: Result<HttpResponse>) -> Fixture {
    let key = TempKey::new(&"a".repeat(64));
    let config = LlamaServerConfig::new(
        std::env::temp_dir().join("llama-server"),
        std::env::temp_dir().join("model.gguf"),
        key.path.clone(),
        19331,
    );
    drop(key);
    let mut responses = ready(&config);
    responses.push(completion_response);
    let mut fixture = make_fixture(responses);
    fixture
        .provider
        .load(&spec(), &CancelToken::new())
        .expect("load");
    fixture
}

#[test]
fn request_timeout_kills_server_and_unloads() {
    let mut fixture = loaded_fixture(Err(CoreError::Timeout(
        "llama-server request exceeded 120 seconds".to_string(),
    )));
    let error = fixture
        .provider
        .complete(&request(), &CancelToken::new())
        .expect_err("timeout must propagate");
    assert!(matches!(error, CoreError::Timeout(_)));
    assert!(!fixture.provider.is_loaded());
    assert_eq!(fixture.process.lock().expect("process state").kills, 1);
    assert_eq!(fixture.provider.usage(), ResourceUsage::default());
}

#[test]
fn transport_and_status_errors_kill_server() {
    for failure in [
        Err(CoreError::ModelUnavailable("connection reset".to_string())),
        Err(CoreError::Internal("broken pipe".to_string())),
        response(500, json!({"error": "out of memory"})),
        Ok(HttpResponse {
            status: 200,
            body: b"not json".to_vec(),
        }),
    ] {
        let mut fixture = loaded_fixture(failure);
        fixture
            .provider
            .complete(&request(), &CancelToken::new())
            .expect_err("failed request must error");
        assert!(!fixture.provider.is_loaded());
        assert_eq!(fixture.process.lock().expect("process state").kills, 1);
    }
}

#[test]
fn server_is_relaunched_after_a_timeout_kill() {
    let mut fixture = loaded_fixture(Err(CoreError::Timeout("slow".to_string())));
    let cancel = CancelToken::new();
    fixture
        .provider
        .complete(&request(), &cancel)
        .expect_err("timeout");
    {
        let mut http = fixture.http.lock().expect("http state");
        http.responses.extend(ready(&fixture.config));
        http.responses
            .push_back(completion("{\"type\":\"noop\",\"text\":\"ok\"}"));
        http.responses.push_back(metrics());
    }
    fixture.provider.load(&spec(), &cancel).expect("reload");
    fixture
        .provider
        .complete(&request(), &cancel)
        .expect("completion after reload");
    let process = fixture.process.lock().expect("process state");
    assert_eq!(process.launches.len(), 2);
    assert_eq!(process.kills, 1);
}

#[test]
fn not_loaded_error_does_not_touch_any_process() {
    let mut fixture = make_fixture(Vec::new());
    let error = fixture
        .provider
        .complete(&request(), &CancelToken::new())
        .expect_err("not loaded");
    assert!(matches!(error, CoreError::ModelUnavailable(_)));
    assert_eq!(fixture.process.lock().expect("process state").kills, 0);
}

#[test]
fn usage_counts_only_private_memory_against_budget() {
    use crate::diagnostics::ProcessMemory;
    let usage = usage_from_memory(ProcessMemory {
        resident_bytes: Some(1_200),
        private_bytes: Some(200),
        shared_bytes: Some(1_000),
        peak_resident_bytes: Some(1_300),
        virtual_bytes: None,
    });
    assert_eq!(usage.private_bytes, 200);
    assert_eq!(usage.shared_bytes, 1_000);
    assert!(usage.reporting_complete);

    let unknown = usage_from_memory(ProcessMemory {
        resident_bytes: Some(1_200),
        ..ProcessMemory::default()
    });
    assert!(
        !unknown.reporting_complete,
        "RSS alone must not pass as private"
    );
    assert_eq!(unknown.private_bytes, 0);
}
