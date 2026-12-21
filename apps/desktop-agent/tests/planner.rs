use desktop_agent::{Brain, LlamaServerPlanner, PlanContext, Planner, PlannerConfig, PlannerKind};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{self, Receiver};
use std::thread::{self, JoinHandle};
use std::time::Duration;

fn fake_server(
    response_body: String,
    delay: Duration,
) -> (String, Receiver<String>, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (send, receive) = mpsc::channel();
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let request = read_request(&stream);
        send.send(request).unwrap();
        thread::sleep(delay);
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            response_body.len(),
            response_body
        );
        let _ = stream.write_all(response.as_bytes());
    });
    (format!("http://{address}"), receive, handle)
}

fn read_request(stream: &TcpStream) -> String {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut head = String::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert!(!line.is_empty(), "connection ended before headers");
        let done = line == "\r\n";
        head.push_str(&line);
        if done {
            break;
        }
        assert!(head.len() < 64 * 1024, "headers too large");
    }
    let content_length = head
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.trim().parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = vec![0; content_length];
    reader.read_exact(&mut body).unwrap();
    format!("{head}{}", String::from_utf8_lossy(&body))
}

fn request_json(request: &str) -> Value {
    let (_, body) = request.split_once("\r\n\r\n").unwrap();
    serde_json::from_str(body).unwrap()
}

fn reply(content: &str) -> String {
    json!({"choices": [{"message": {"content": content}}]}).to_string()
}

fn run_local(response_body: String, task: &str) -> (Value, String, JoinHandle<()>) {
    let (url, requests, handle) = fake_server(response_body, Duration::ZERO);
    let config = PlannerConfig {
        planner: PlannerKind::Local,
        llama_url: url,
        llama_model: "test-model".into(),
        ..PlannerConfig::default()
    };
    let planner = config.build().unwrap();
    let result = Brain::new(planner).handle(&json!({
        "op": "run_task",
        "text": task,
        "mode": "guide"
    }));
    let request = requests.recv_timeout(Duration::from_secs(2)).unwrap();
    (result, request, handle)
}

#[test]
fn good_reply_uses_chat_endpoint_prompt_and_gate() {
    let (result, request, handle) = run_local(reply("press ctrl+t\n"), "open a new tab");
    assert_eq!(result["value"]["outcome"], "completed", "{result}");
    assert!(result["value"]["notes"][0]
        .as_str()
        .unwrap()
        .contains("not sent"));
    assert!(request.starts_with("POST /v1/chat/completions HTTP/1.1\r\n"));
    let body = request_json(&request);
    assert_eq!(body["model"], "test-model");
    assert_eq!(body["stream"], false);
    assert!(body["messages"][0]["content"]
        .as_str()
        .unwrap()
        .contains("You are Freefall"));
    assert!(body["messages"][1]["content"]
        .as_str()
        .unwrap()
        .contains("open a new tab"));
    handle.join().unwrap();
}

#[test]
fn risky_replies_are_not_auto_approved() {
    let (result, _request, handle) =
        run_local(reply("press alt+f4\ntype \"format c:\"\n"), "close this");
    let notes = result["value"]["notes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(notes.contains("needs your OK"), "{notes}");
    assert!(notes.contains("blocked"), "{notes}");
    assert!(!notes.contains("would press alt+f4"), "{notes}");
    assert!(!notes.contains("would type"), "{notes}");
    assert_eq!(result["value"]["outcome"], "needs_input", "{result}");
    handle.join().unwrap();
}

#[test]
fn prose_only_reply_needs_input() {
    let (result, _request, handle) = run_local(reply("I need a screenshot first."), "do something");
    assert_eq!(result["value"]["outcome"], "needs_input", "{result}");
    assert!(result["value"]["notes"][0]
        .as_str()
        .unwrap()
        .contains("no command lines"));
    handle.join().unwrap();
}

#[test]
fn timeout_is_an_error() {
    let (url, requests, handle) = fake_server(reply("press ctrl+t\n"), Duration::from_millis(250));
    let mut planner =
        LlamaServerPlanner::with_timeout(&url, "test-model", Duration::from_millis(30)).unwrap();
    let error = planner.plan("open a new tab").unwrap_err();
    assert!(error.contains("timed out"), "{error}");
    requests.recv_timeout(Duration::from_secs(2)).unwrap();
    handle.join().unwrap();
}

#[test]
fn bad_json_is_an_error() {
    let (url, requests, handle) = fake_server("not json".into(), Duration::ZERO);
    let mut planner = LlamaServerPlanner::new(&url, "test-model").unwrap();
    let error = planner.plan("open a new tab").unwrap_err();
    assert!(error.contains("bad JSON"), "{error}");
    requests.recv_timeout(Duration::from_secs(2)).unwrap();
    handle.join().unwrap();
}

#[test]
fn text_only_planner_omits_jpeg_by_default() {
    let (url, requests, handle) = fake_server(reply("done \"ok\""), Duration::ZERO);
    let mut planner = LlamaServerPlanner::new(&url, "test-model").unwrap();
    let context = PlanContext {
        frame_seq: Some(7),
        frame_width: Some(1280),
        frame_height: Some(800),
        frame_jpeg: Some(vec![0xff, 0xd8, 0xff, 0xd9]),
        ..PlanContext::default()
    };
    planner
        .plan_with_context("open my inbox", &context)
        .unwrap();
    let request = requests.recv_timeout(Duration::from_secs(2)).unwrap();
    let body = request_json(&request);
    let content = body["messages"][1]["content"].as_str().unwrap();
    assert!(content.contains("No screenshot is attached"));
    assert!(!content.contains("data:image"));
    handle.join().unwrap();
}

#[test]
fn context_reply_attaches_the_frame_and_turn_details() {
    let (url, requests, handle) = fake_server(reply("done \"ok\""), Duration::ZERO);
    let mut planner = LlamaServerPlanner::new(&url, "test-model")
        .unwrap()
        .with_screenshots(true);
    let context = PlanContext {
        frame_seq: Some(7),
        frame_width: Some(1280),
        frame_height: Some(800),
        frame_jpeg: Some(vec![0xff, 0xd8, 0xff, 0xd9]),
        history: vec!["c_1 ok".into()],
        turn: 2,
        ..PlanContext::default()
    };
    let result = planner
        .plan_with_context("open my inbox", &context)
        .unwrap();
    assert_eq!(result, "done \"ok\"");
    let request = requests.recv_timeout(Duration::from_secs(2)).unwrap();
    let body = request_json(&request);
    let content = body["messages"][1]["content"].as_array().unwrap();
    assert!(content[0]["text"].as_str().unwrap().contains("frame 7"));
    assert!(content[0]["text"].as_str().unwrap().contains("Turn 2 of 6"));
    assert!(content[1]["image_url"]["url"]
        .as_str()
        .unwrap()
        .starts_with("data:image/jpeg;base64,"));
    handle.join().unwrap();
}

#[test]
fn vision_does_not_opt_the_text_primary_into_screenshots() {
    let primary_only = PlannerConfig {
        send_screenshots: true,
        ..PlannerConfig::default()
    };
    assert!(primary_only.primary_send_screenshots());

    let mut with_vision = PlannerConfig {
        vision_url: Some("http://127.0.0.1:8081".into()),
        send_screenshots: true,
        ..PlannerConfig::default()
    };
    assert!(!with_vision.primary_send_screenshots());
    with_vision.primary_send_screenshots = Some(true);
    assert!(with_vision.primary_send_screenshots());
    with_vision.send_screenshots = false;
    assert!(!with_vision.primary_send_screenshots());
}

#[test]
fn config_defaults_to_lines_and_local_url_is_loopback_only() {
    let config = PlannerConfig::default();
    assert_eq!(config.planner, PlannerKind::Lines);
    assert_eq!(config.llama_model, "LFM 3 1.7B");
    assert!(!config.send_screenshots);
    let parsed: PlannerConfig = serde_json::from_str(
        r#"{"planner":"local","llama_url":"http://127.0.0.1:9000","llama_model":"test-model"}"#,
    )
    .unwrap();
    assert_eq!(parsed.planner, PlannerKind::Local);
    assert_eq!(parsed.llama_model, "test-model");
    assert!(serde_json::from_str::<PlannerConfig>(r#"{"mistral_api_key":"not-a-key"}"#).is_err());
    assert!(LlamaServerPlanner::new("http://localhost:8080", "test-model").is_err());
    assert!(LlamaServerPlanner::new("http://127.0.0.1.example", "test-model").is_err());
    assert!(LlamaServerPlanner::new("https://127.0.0.1:8080", "test-model").is_err());
}
