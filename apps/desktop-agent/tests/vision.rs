use desktop_agent::vision::{resolve_named_clicks, LlamaVisionResolver, VisionResolver};
use desktop_agent::{check_lines_with_context, PlanContext, PlannerConfig};
use freefall_lines::elements::parse_table;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{self, Receiver};
use std::thread::{self, JoinHandle};
use std::time::Duration;

fn fake_server(content: &str) -> (String, Receiver<String>, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let body = json!({"choices": [{"message": {"content": content}}]}).to_string();
    let (send, receive) = mpsc::channel();
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let request = read_request(&stream);
        send.send(request).unwrap();
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        stream.write_all(response.as_bytes()).unwrap();
    });
    (format!("http://{address}"), receive, handle)
}

fn read_request(stream: &TcpStream) -> String {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut head = String::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert!(!line.is_empty());
        let done = line == "\r\n";
        head.push_str(&line);
        if done {
            break;
        }
        assert!(head.len() < 64 * 1024);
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

fn context() -> PlanContext {
    PlanContext {
        frame_seq: Some(7),
        frame_width: Some(1280),
        frame_height: Some(800),
        frame_jpeg: Some(vec![0xff, 0xd8, 0xff, 0xd9]),
        ..PlanContext::default()
    }
}

fn table(title: &str) -> freefall_lines::elements::ElementTable {
    let value = json!({
        "table": "table-7",
        "frame_seq": 7,
        "frame": [1280, 800],
        "elements": [{
            "n": 1,
            "role": "button",
            "title": title,
            "x": 560,
            "y": 280,
            "w": 120,
            "h": 40,
            "enabled": true
        }]
    });
    parse_table(value.as_object().unwrap()).unwrap()
}

struct FakeVision {
    result: Option<(i64, i64)>,
    calls: usize,
}

impl VisionResolver for FakeVision {
    fn locate(
        &mut self,
        _target: &str,
        _context: &PlanContext,
    ) -> Result<Option<(i64, i64)>, String> {
        self.calls += 1;
        Ok(self.result)
    }
}

#[test]
fn unique_uia_match_wins_without_calling_vision() {
    let mut context = context();
    context.elements = Some(table("Inbox"));
    let mut vision = FakeVision {
        result: Some((1, 2)),
        calls: 0,
    };
    let resolved = resolve_named_clicks(
        "click @\"inbox\"\ndone \"opened\"",
        &context,
        Some(&mut vision),
    )
    .unwrap();
    assert_eq!(resolved, "press #1\ndone \"opened\"");
    assert_eq!(vision.calls, 0);
}

#[test]
fn vision_success_after_uia_miss_is_parsed_and_gated() {
    let mut context = context();
    context.elements = Some(table("Something else"));
    let mut vision = FakeVision {
        result: Some((600, 320)),
        calls: 0,
    };
    let resolved =
        resolve_named_clicks("click @\"Canvas inbox\"", &context, Some(&mut vision)).unwrap();
    assert_eq!(resolved, "click 600 320");
    assert_eq!(vision.calls, 1);
    let checked = check_lines_with_context(&resolved, Some(&context));
    assert_eq!(checked.len(), 1);
    assert_eq!(checked[0].verdict, "allow", "{checked:?}");
}

#[test]
fn vision_miss_is_an_error_instead_of_a_coordinate_guess() {
    let context = context();
    let mut vision = FakeVision {
        result: None,
        calls: 0,
    };
    let error = resolve_named_clicks(
        "click @\"Missing canvas control\"",
        &context,
        Some(&mut vision),
    )
    .unwrap_err();
    assert!(error.contains("on the screen"), "{error}");
    assert_eq!(vision.calls, 1);
}

#[test]
fn http_vision_success_sends_jpeg_only_to_loopback() {
    let (url, requests, handle) = fake_server("click 600 320");
    let mut resolver =
        LlamaVisionResolver::with_timeout(&url, "fake-vision", Duration::from_secs(2))
            .unwrap()
            .with_screenshots(true);
    let point = resolver.locate("Canvas inbox", &context()).unwrap();
    assert_eq!(point, Some((600, 320)));
    let request = requests.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(request.starts_with("POST /v1/chat/completions HTTP/1.1\r\n"));
    let body = request_json(&request);
    assert_eq!(body["model"], "fake-vision");
    assert!(body["messages"][1]["content"][1]["image_url"]["url"]
        .as_str()
        .unwrap()
        .starts_with("data:image/jpeg;base64,"));
    handle.join().unwrap();
}

#[test]
fn http_vision_miss_returns_none() {
    let (url, requests, handle) = fake_server("say \"not found\"");
    let mut resolver =
        LlamaVisionResolver::with_timeout(&url, "fake-vision", Duration::from_secs(2))
            .unwrap()
            .with_screenshots(true);
    assert_eq!(resolver.locate("Missing", &context()).unwrap(), None);
    requests.recv_timeout(Duration::from_secs(2)).unwrap();
    handle.join().unwrap();
}

#[test]
fn screenshots_are_not_sent_without_opt_in() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let mut resolver =
        LlamaVisionResolver::with_timeout(&url, "fake-vision", Duration::from_millis(100)).unwrap();
    assert_eq!(resolver.locate("Inbox", &context()).unwrap(), None);
    assert!(listener.accept().is_err());
}

#[test]
fn vision_defaults_off_and_rejects_non_loopback_urls() {
    let config = PlannerConfig::default();
    assert_eq!(config.vision_url, None);
    assert!(!config.send_screenshots);
    assert!(LlamaVisionResolver::with_timeout(
        "http://127.0.0.1.example:8080",
        "fake-vision",
        Duration::from_secs(1),
    )
    .is_err());
    assert!(LlamaVisionResolver::with_timeout(
        "https://127.0.0.1:8080",
        "fake-vision",
        Duration::from_secs(1),
    )
    .is_err());
}

#[test]
fn deixis_gets_the_picture_first_and_answers_in_thousandths() {
    for (reply, expected) in [
        (r#"{"x": 500, "y": 250}"#, Some((640, 200))),
        (r#"{"x": 1000, "y": 1000}"#, Some((1279, 799))),
        (r#"{"not_found": true}"#, None),
        (r#"{"x": 1200, "y": 250}"#, None),
        ("click 600 320", None),
    ] {
        let (url, requests, handle) = fake_server(reply);
        let timeout = Duration::from_secs(2);
        let mut eyes = LlamaVisionResolver::with_timeout(&url, "Deixis-0.8B", timeout)
            .unwrap()
            .with_screenshots(true);
        let point = eyes.locate("Canvas inbox", &context()).unwrap();
        assert_eq!(point, expected, "{reply}");
        let body = request_json(&requests.recv_timeout(timeout).unwrap());
        let content = &body["messages"][0]["content"];
        assert_eq!(content[0]["type"], "image_url");
        let question = content[1]["text"].as_str().unwrap();
        assert!(question.ends_with("Your target is:\nCanvas inbox"), "{question}");
        handle.join().unwrap();
    }
}

/// With a real one: DEIXIS_URL=http://127.0.0.1:8081 DEIXIS_PICTURE=a.jpg
/// DEIXIS_ASK="1280,800,search box,600,20,900,60" (size, name, its box).
#[test]
#[ignore = "needs a running llama-server with Deixis and a screenshot"]
fn a_real_deixis_finds_a_button() {
    let var = |name: &str| std::env::var(name).unwrap();
    let ask = var("DEIXIS_ASK");
    let ask: Vec<&str> = ask.split(',').collect();
    let number = |at: usize| ask[at].parse::<i64>().unwrap();
    let context = PlanContext {
        frame_width: Some(number(0) as u32),
        frame_height: Some(number(1) as u32),
        frame_jpeg: Some(std::fs::read(var("DEIXIS_PICTURE")).unwrap()),
        ..PlanContext::default()
    };
    let timeout = Duration::from_secs(120);
    let mut eyes = LlamaVisionResolver::with_timeout(&var("DEIXIS_URL"), "Deixis-0.8B", timeout)
        .unwrap()
        .with_screenshots(true);
    let (x, y) = eyes.locate(ask[2], &context).unwrap().expect("not found");
    println!("{x} {y}");
    assert!((number(3)..=number(5)).contains(&x) && (number(4)..=number(6)).contains(&y));
}
