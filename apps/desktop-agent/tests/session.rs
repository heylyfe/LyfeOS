use desktop_agent::session::{Session, SessionHandle};
use desktop_agent::vision::VisionResolver;
use desktop_agent::{Brain, EchoSettings, LinesPlanner, LocalState, PlanContext, Planner};
use freefall_client_core::fakes::{self, FakeConfirmer, FakeHandles};
use freefall_client_core::overlay::{Ink, Overlay};
use freefall_client_core::privacy::{AxNode, CaptureScope, TargetBinding};
use freefall_client_core::protocol::{BrainEvent, Mode};
use freefall_client_core::safety::{ConfirmAnswer, Decision, UserEvent, UserEventKind};
use freefall_client_core::transport::{mem_pair, MemTransport, WsTransport};
use freefall_client_core::{Client, ClientConfig};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const APP: TargetBinding = TargetBinding {
    pid: 4242,
    start_time: 1,
};

struct ScriptedPlanner {
    replies: VecDeque<Result<String, String>>,
    contexts: Arc<Mutex<Vec<PlanContext>>>,
}

impl ScriptedPlanner {
    fn new(replies: Vec<Result<String, String>>) -> (Self, Arc<Mutex<Vec<PlanContext>>>) {
        let contexts = Arc::new(Mutex::new(Vec::new()));
        (
            Self {
                replies: replies.into(),
                contexts: contexts.clone(),
            },
            contexts,
        )
    }

    fn next(&mut self) -> Result<String, String> {
        self.replies
            .pop_front()
            .unwrap_or_else(|| Err("no scripted planner reply".into()))
    }
}

impl Planner for ScriptedPlanner {
    fn plan(&mut self, _task: &str) -> Result<String, String> {
        self.next()
    }

    fn plan_with_context(&mut self, _task: &str, context: &PlanContext) -> Result<String, String> {
        self.contexts.lock().unwrap().push(context.clone());
        self.next()
    }
}

struct CountingPlanner(Arc<AtomicUsize>);

impl Planner for CountingPlanner {
    fn plan(&mut self, _task: &str) -> Result<String, String> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok("done \"model\"".into())
    }
}

struct SlowPlanner;

impl Planner for SlowPlanner {
    fn plan(&mut self, _task: &str) -> Result<String, String> {
        std::thread::sleep(Duration::from_millis(80));
        Err("planner timed out".into())
    }
}

struct StaticVision(Option<(i64, i64)>);

impl VisionResolver for StaticVision {
    fn locate(
        &mut self,
        _target: &str,
        _context: &PlanContext,
    ) -> Result<Option<(i64, i64)>, String> {
        Ok(self.0)
    }
}

type Release = Arc<(Mutex<bool>, Condvar)>;

#[derive(Default, Clone)]
struct RecordingOverlay {
    drawn: Rc<RefCell<Vec<String>>>,
}

impl Overlay for RecordingOverlay {
    fn supports_draw(&self) -> bool {
        true
    }

    fn draw(&mut self, ink: Ink) -> Result<(), String> {
        self.drawn
            .borrow_mut()
            .push(format!("{} {}", ink.shape, ink.args));
        Ok(())
    }

    fn label(&mut self, _label: &str, _detail: Option<&str>) {}
    fn fly_to(&mut self, _x: f64, _y: f64) {}
    fn say(&mut self, _text: &str) {}
    fn finish(&mut self, _ok: bool) {}
}

struct BlockingPlanner {
    started: Arc<AtomicBool>,
    release: Release,
}

impl BlockingPlanner {
    fn new() -> (Self, Arc<AtomicBool>, Release) {
        let started = Arc::new(AtomicBool::new(false));
        let release = Arc::new((Mutex::new(false), Condvar::new()));
        (
            Self {
                started: started.clone(),
                release: release.clone(),
            },
            started,
            release,
        )
    }

    fn wait(&self) -> Result<String, String> {
        self.started.store(true, Ordering::SeqCst);
        let (lock, changed) = &*self.release;
        let mut released = lock.lock().unwrap();
        while !*released {
            released = changed.wait(released).unwrap();
        }
        Ok("press ctrl+t\ndone \"late reply\"".into())
    }
}

impl Planner for BlockingPlanner {
    fn plan(&mut self, _task: &str) -> Result<String, String> {
        self.wait()
    }

    fn plan_with_context(&mut self, _task: &str, _context: &PlanContext) -> Result<String, String> {
        self.wait()
    }
}

struct Harness {
    client: Option<Client<MemTransport>>,
    brain: Option<JoinHandle<Result<(), String>>>,
    handles: FakeHandles,
}

impl Harness {
    fn start(
        mode: Mode,
        planner: Box<dyn Planner>,
        settings: EchoSettings,
    ) -> Result<Self, String> {
        let (backends, handles) = fakes::backends(Some(APP));
        Self::start_backends(mode, planner, settings, backends, handles)
    }

    fn start_backends(
        mode: Mode,
        planner: Box<dyn Planner>,
        settings: EchoSettings,
        backends: freefall_client_core::backend::Backends,
        handles: FakeHandles,
    ) -> Result<Self, String> {
        Self::start_backends_inner(mode, planner, None, settings, backends, handles)
    }

    fn start_vision(
        mode: Mode,
        planner: Box<dyn Planner>,
        vision: Box<dyn VisionResolver>,
        settings: EchoSettings,
    ) -> Result<Self, String> {
        let (backends, handles) = fakes::backends(Some(APP));
        Self::start_backends_inner(mode, planner, Some(vision), settings, backends, handles)
    }

    fn start_local(
        mode: Mode,
        planner: Box<dyn Planner>,
        settings: EchoSettings,
        local: LocalState,
    ) -> Result<(Self, SessionHandle), String> {
        let (backends, handles) = fakes::backends(Some(APP));
        let (client_transport, brain_transport) = mem_pair();
        let handle = SessionHandle::with_local_state(local);
        let brain_handle = handle.clone();
        let brain = std::thread::spawn(move || {
            Session::with_handle(brain_transport, planner, settings, None, brain_handle).run()
        });
        let mut config = ClientConfig::new("freefall-windows/0.3");
        config.mode = mode;
        config.drive_consent = mode == Mode::Drive;
        config.scope = CaptureScope::Private {
            display: 1,
            binding: APP,
            name: "FixtureApp".into(),
        };
        let mut client = Client::new(config, client_transport, backends);
        if let Err(error) = client.start(Duration::from_secs(2)) {
            drop(client);
            let _ = brain.join();
            return Err(error);
        }
        Ok((
            Self {
                client: Some(client),
                brain: Some(brain),
                handles,
            },
            handle,
        ))
    }

    fn start_backends_inner(
        mode: Mode,
        planner: Box<dyn Planner>,
        vision: Option<Box<dyn VisionResolver>>,
        settings: EchoSettings,
        backends: freefall_client_core::backend::Backends,
        handles: FakeHandles,
    ) -> Result<Self, String> {
        let (client_transport, brain_transport) = mem_pair();
        let brain = std::thread::spawn(move || {
            Session::with_vision(brain_transport, planner, vision, settings, None).run()
        });
        let mut config = ClientConfig::new("freefall-windows/0.3");
        config.mode = mode;
        config.drive_consent = mode == Mode::Drive;
        config.scope = CaptureScope::Private {
            display: 1,
            binding: APP,
            name: "FixtureApp".into(),
        };
        let mut client = Client::new(config, client_transport, backends);
        if let Err(error) = client.start(Duration::from_secs(2)) {
            drop(client);
            let _ = brain.join();
            return Err(error);
        }
        Ok(Self {
            client: Some(client),
            brain: Some(brain),
            handles,
        })
    }

    fn client(&mut self) -> &mut Client<MemTransport> {
        self.client.as_mut().unwrap()
    }

    fn close(mut self) {
        self.client.take();
        if let Some(brain) = self.brain.take() {
            let _ = brain.join();
        }
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        self.client.take();
        if let Some(brain) = self.brain.take() {
            let _ = brain.join();
        }
    }
}

fn wait_for_state(harness: &mut Harness, states: &[&str]) -> Vec<BrainEvent> {
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut events = Vec::new();
    let mut last_capture = Instant::now() - Duration::from_secs(1);
    while Instant::now() < deadline {
        let event = harness
            .client()
            .pump(Duration::from_millis(40))
            .unwrap_or_else(|error| panic!("client pump failed: {error}"));
        if let Some(event) = event {
            let finished = match &event {
                BrainEvent::TaskUpdated(update) => states.contains(&update.state.as_str()),
                _ => false,
            };
            events.push(event);
            if finished {
                return events;
            }
        }
        if last_capture.elapsed() >= Duration::from_millis(40) {
            harness.client().capture_once().unwrap();
            last_capture = Instant::now();
        }
    }
    let results = harness.client().results.clone();
    let log = harness.client().log.clone();
    panic!("task did not reach {states:?}: events={events:?} results={results:?} log={log:?}");
}

fn run_task(harness: &mut Harness, text: &str, states: &[&str]) -> Vec<BrainEvent> {
    harness.client().capture_once().unwrap();
    harness.client().send_text(text).unwrap();
    wait_for_state(harness, states)
}

fn local_state(name: &str) -> (LocalState, std::path::PathBuf) {
    let root = std::env::temp_dir().join(format!(
        "desktop-agent-session-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    (LocalState::with_root(root.clone()), root)
}

fn wait_task_id(harness: &mut Harness, id: u64, state: &str) -> Vec<BrainEvent> {
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut events = Vec::new();
    while Instant::now() < deadline {
        if let Some(event) = harness.client().pump(Duration::from_millis(40)).unwrap() {
            let finished = matches!(&event, BrainEvent::TaskUpdated(update) if update.task_id == json!(id) && update.state == state);
            events.push(event);
            if finished {
                return events;
            }
        }
        harness.client().capture_once().unwrap();
    }
    let results = harness.client().results.clone();
    let log = harness.client().log.clone();
    panic!("task {id} did not reach {state}: events={events:?} results={results:?} log={log:?}");
}

fn save_macro(control: &mut Brain, id: u64, name: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut last = Value::Null;
    while Instant::now() < deadline {
        last = control.handle(&json!({"op": "save_macro", "id": id, "name": name}));
        if last["value"].is_object() {
            return last;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("macro was not saved: {last}");
}

#[test]
fn drive_task_captures_and_executes_safe_lines() {
    let (planner, contexts) =
        ScriptedPlanner::new(vec![Ok("press ctrl+t\ndone \"opened a tab\"".into())]);
    let mut harness = Harness::start(
        Mode::Drive,
        Box::new(planner),
        EchoSettings {
            drive_enabled: true,
        },
    )
    .unwrap();
    let events = run_task(&mut harness, "open my inbox", &["done"]);
    assert!(!harness.handles.posted.borrow().is_empty());
    assert!(harness.client().results.iter().all(|result| result.ok));
    assert!(harness
        .client()
        .labels
        .iter()
        .any(|label| label == "Echo is acting"));
    assert!(events
        .iter()
        .any(|event| matches!(event, BrainEvent::TaskUpdated(update) if update.state == "done")));
    let contexts = contexts.lock().unwrap();
    assert!(contexts[0]
        .frame_jpeg
        .as_ref()
        .is_some_and(|jpeg| !jpeg.is_empty()));
    assert!(contexts[0].elements.is_some());
    drop(contexts);
    harness.close();
}

#[test]
fn a_fresh_frame_and_results_start_a_bounded_second_turn() {
    let (planner, contexts) = ScriptedPlanner::new(vec![
        Ok("press ctrl+t".into()),
        Ok("done \"finished\"".into()),
    ]);
    let mut harness =
        Harness::start(Mode::Background, Box::new(planner), EchoSettings::default()).unwrap();
    run_task(&mut harness, "open a tab", &["done"]);
    let contexts = contexts.lock().unwrap();
    assert_eq!(contexts.len(), 2, "{contexts:?}");
    assert_eq!(contexts[1].turn, 2);
    assert!(!contexts[1].history.is_empty());
    drop(contexts);
    assert!(!harness.handles.posted.borrow().is_empty());
    harness.close();
}

#[test]
fn uia_element_click_and_type_use_the_fake_accessibility_backend() {
    let (backends, handles) = fakes::backends(Some(APP));
    handles.tree.borrow_mut().push(AxNode {
        role: "button".into(),
        title: Some("Inbox".into()),
        enabled: true,
        owner: Some(APP),
        rect: [600, 300, 100, 40],
        ..Default::default()
    });
    handles.tree.borrow_mut().push(AxNode {
        role: "field".into(),
        title: Some("Search".into()),
        enabled: true,
        owner: Some(APP),
        rect: [540, 360, 240, 40],
        ..Default::default()
    });
    let (planner, _) = ScriptedPlanner::new(vec![Ok(
        "press #1\ntype #2 \"hello\"\ndone \"filled\"".into(),
    )]);
    let mut harness = Harness::start_backends(
        Mode::Background,
        Box::new(planner),
        EchoSettings::default(),
        backends,
        handles,
    )
    .unwrap();
    let events = run_task(&mut harness, "open my inbox", &["done"]);
    let acted = harness.handles.acted.borrow().clone();
    let results = harness.client().results.clone();
    let said = harness.client().said.clone();
    let log = harness.client().log.clone();
    assert_eq!(
        acted.len(),
        2,
        "acted={acted:?} events={events:?} results={results:?} said={said:?} log={log:?}"
    );
    assert!(harness.handles.posted.borrow().is_empty());
    harness.close();
}

#[test]
fn vision_fallback_success_executes_the_resolved_click() {
    let (planner, _) =
        ScriptedPlanner::new(vec![Ok("click @\"Canvas inbox\"\ndone \"opened\"".into())]);
    let mut harness = Harness::start_vision(
        Mode::Background,
        Box::new(planner),
        Box::new(StaticVision(Some((600, 320)))),
        EchoSettings::default(),
    )
    .unwrap();
    run_task(&mut harness, "open my inbox", &["done"]);
    assert!(!harness.handles.posted.borrow().is_empty());
    assert!(harness.client().results.iter().all(|result| result.ok));
    harness.close();
}

#[test]
fn vision_fallback_miss_posts_no_input() {
    let (planner, _) = ScriptedPlanner::new(vec![Ok("click @\"Missing canvas control\"".into())]);
    let mut harness = Harness::start_vision(
        Mode::Background,
        Box::new(planner),
        Box::new(StaticVision(None)),
        EchoSettings::default(),
    )
    .unwrap();
    run_task(&mut harness, "open my inbox", &["done"]);
    assert!(harness.handles.posted.borrow().is_empty());
    assert!(harness
        .client()
        .said
        .iter()
        .any(|text| text.contains("could not resolve")));
    harness.close();
}

#[test]
fn risky_line_asks_and_denial_never_posts_input() {
    let (planner, _) = ScriptedPlanner::new(vec![Ok("press alt+f4".into())]);
    let mut harness =
        Harness::start(Mode::Background, Box::new(planner), EchoSettings::default()).unwrap();
    let confirmer = FakeConfirmer::default();
    confirmer
        .script
        .borrow_mut()
        .push(Some(ConfirmAnswer::Denied));
    let asked = confirmer.asked.clone();
    harness.client().set_confirmer(Box::new(confirmer));
    run_task(&mut harness, "close this", &["done"]);
    assert_eq!(asked.borrow().len(), 1);
    assert!(asked.borrow()[0].0.contains("alt+f4"));
    assert!(harness.handles.posted.borrow().is_empty());
    assert!(harness
        .client()
        .confirms
        .iter()
        .any(|(_, approved, _)| !approved));
    harness.close();
}

#[test]
fn confirmation_executes_only_after_an_explicit_approval() {
    let (planner, _) = ScriptedPlanner::new(vec![Ok("press alt+f4".into())]);
    let mut harness =
        Harness::start(Mode::Background, Box::new(planner), EchoSettings::default()).unwrap();
    harness
        .client()
        .set_confirmer(Box::new(FakeConfirmer::default()));
    harness.client().capture_once().unwrap();
    harness.client().send_text("close this").unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while harness.client().pending_confirms().is_empty() && Instant::now() < deadline {
        let _ = harness.client().pump(Duration::from_millis(20)).unwrap();
    }
    let pending = harness.client().pending_confirms();
    assert_eq!(pending.len(), 1);
    assert!(harness.handles.posted.borrow().is_empty());
    harness
        .client()
        .answer_confirm(&pending[0], true, "test")
        .unwrap();
    wait_for_state(&mut harness, &["done"]);
    assert!(!harness.handles.posted.borrow().is_empty());
    assert!(harness
        .client()
        .confirms
        .iter()
        .any(|(_, approved, _)| *approved));
    harness.close();
}

#[test]
fn planner_timeout_finishes_without_executing() {
    let mut harness = Harness::start(
        Mode::Background,
        Box::new(SlowPlanner),
        EchoSettings::default(),
    )
    .unwrap();
    run_task(&mut harness, "do something", &["done"]);
    assert!(harness
        .client()
        .said
        .iter()
        .any(|text| text.contains("timed out")));
    assert!(harness.handles.posted.borrow().is_empty());
    harness.close();
}

#[test]
fn escape_twice_is_a_kill_hotkey_even_while_planning() {
    let (planner, started, release) = BlockingPlanner::new();
    let mut harness =
        Harness::start(Mode::Guide, Box::new(planner), EchoSettings::default()).unwrap();
    harness.client().capture_once().unwrap();
    harness.client().send_text("open my inbox").unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while !started.load(Ordering::SeqCst) && Instant::now() < deadline {
        let _ = harness.client().pump(Duration::from_millis(20)).unwrap();
    }
    assert!(started.load(Ordering::SeqCst));
    let escape = |t| UserEvent {
        kind: UserEventKind::KeyDown { escape: true },
        tag: 0,
        t,
    };
    assert_eq!(
        harness.client().on_user_event(escape(1.0)).unwrap(),
        Decision::Ignore
    );
    assert_eq!(
        harness.client().on_user_event(escape(1.2)).unwrap(),
        Decision::KillAll
    );
    wait_for_state(&mut harness, &["stopped"]);
    let (lock, changed) = &*release;
    *lock.lock().unwrap() = true;
    changed.notify_all();
    harness.close();
}

#[test]
fn cancel_interrupts_a_blocked_planner_and_ignores_its_late_reply() {
    let (planner, started, release) = BlockingPlanner::new();
    let mut harness = Harness::start(
        Mode::Drive,
        Box::new(planner),
        EchoSettings {
            drive_enabled: true,
        },
    )
    .unwrap();
    harness.client().capture_once().unwrap();
    harness.client().send_text("open my inbox").unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while !started.load(Ordering::SeqCst) && Instant::now() < deadline {
        let _ = harness.client().pump(Duration::from_millis(20)).unwrap();
    }
    assert!(started.load(Ordering::SeqCst));
    let before = Instant::now();
    harness.client().dismiss_task(&json!(1)).unwrap();
    wait_for_state(&mut harness, &["stopped"]);
    assert!(before.elapsed() < Duration::from_secs(1));
    assert!(harness.handles.posted.borrow().is_empty());
    let (lock, changed) = &*release;
    *lock.lock().unwrap() = true;
    changed.notify_all();
    std::thread::sleep(Duration::from_millis(100));
    assert!(harness.handles.posted.borrow().is_empty());
    harness.close();
}

#[test]
fn guide_is_the_default_and_never_posts_acting_lines() {
    let (planner, _) = ScriptedPlanner::new(vec![Ok("press ctrl+t\ndone \"guide\"".into())]);
    let mut harness =
        Harness::start(Mode::Guide, Box::new(planner), EchoSettings::default()).unwrap();
    run_task(&mut harness, "open a tab", &["done"]);
    assert!(harness.handles.posted.borrow().is_empty());
    assert!(harness
        .client()
        .said
        .iter()
        .any(|text| text.starts_with("Guide:")));
    harness.close();
}

#[test]
fn guide_point_draws_a_note_without_posting_input() {
    let (planner, _) =
        ScriptedPlanner::new(vec![Ok("point 600 320 \"Inbox\"\ndone \"pointed\"".into())]);
    let mut harness =
        Harness::start(Mode::Guide, Box::new(planner), EchoSettings::default()).unwrap();
    let overlay = RecordingOverlay::default();
    let drawn = overlay.drawn.clone();
    harness.client().set_overlay(Box::new(overlay));
    run_task(&mut harness, "show my inbox", &["done"]);
    assert!(drawn
        .borrow()
        .iter()
        .any(|entry| entry.contains("note") && entry.contains("Inbox")));
    assert!(harness.handles.posted.borrow().is_empty());
    harness.close();
}

#[test]
fn drive_is_refused_without_the_stored_settings_choice() {
    let (planner, _) = ScriptedPlanner::new(vec![Ok("done \"no\"".into())]);
    let error = Harness::start(Mode::Drive, Box::new(planner), EchoSettings::default())
        .err()
        .unwrap_or_else(|| panic!("Drive unexpectedly started"));
    assert!(!error.is_empty());
}

#[test]
fn real_loopback_websocket_runs_the_same_fake_client() {
    let listener = desktop_agent::session::bind(0).unwrap();
    let address = listener.local_addr().unwrap();
    let (planner, _) = ScriptedPlanner::new(vec![Ok("press ctrl+t\ndone \"socket\"".into())]);
    let server = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        desktop_agent::session::serve_one(stream, Box::new(planner), EchoSettings::default(), None)
    });
    let url = format!("ws://{address}/v1/session");
    let transport = WsTransport::connect(&url, Duration::from_secs(2)).unwrap();
    let (backends, handles) = fakes::backends(Some(APP));
    let mut config = ClientConfig::new("freefall-windows/0.3");
    config.mode = Mode::Background;
    config.scope = CaptureScope::Private {
        display: 1,
        binding: APP,
        name: "FixtureApp".into(),
    };
    let mut client = Client::new(config, transport, backends);
    client.start(Duration::from_secs(2)).unwrap();
    client.capture_once().unwrap();
    client.send_text("open my inbox").unwrap();
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut done = false;
    while Instant::now() < deadline && !done {
        if let Some(BrainEvent::TaskUpdated(update)) =
            client.pump(Duration::from_millis(40)).unwrap()
        {
            done = update.state == "done";
        }
        if !done {
            client.capture_once().unwrap();
        }
    }
    assert!(done, "results={:?} log={:?}", client.results, client.log);
    assert!(!handles.posted.borrow().is_empty());
    drop(client);
    server.join().unwrap().unwrap();
}

#[test]
fn workspaces_control_task_executes_and_reports_session_status() {
    let (client_transport, brain_transport) = mem_pair();
    let handle = SessionHandle::new();
    let brain_handle = handle.clone();
    let (planner, _) = ScriptedPlanner::new(vec![
        Ok("press ctrl+t\ndone \"control\"".into()),
        Ok("press alt+f4".into()),
    ]);
    let brain = std::thread::spawn(move || {
        Session::with_handle(
            brain_transport,
            Box::new(planner),
            EchoSettings::default(),
            None,
            brain_handle,
        )
        .run()
    });
    let (backends, handles) = fakes::backends(Some(APP));
    let mut config = ClientConfig::new("freefall-windows/0.3");
    config.mode = Mode::Background;
    config.scope = CaptureScope::Private {
        display: 1,
        binding: APP,
        name: "FixtureApp".into(),
    };
    let mut client = Client::new(config, client_transport, backends);
    client.start(Duration::from_secs(2)).unwrap();
    client.capture_once().unwrap();
    std::thread::sleep(Duration::from_millis(80));
    let mut control = Brain::with_session(Box::new(LinesPlanner), handle.clone());
    let response = control.handle(&json!({
        "op": "run_task",
        "text": "press ctrl+t",
        "mode": "background"
    }));
    let id = response["value"]["task_id"].as_u64().unwrap();
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut done = false;
    while Instant::now() < deadline && !done {
        if let Some(BrainEvent::TaskUpdated(update)) =
            client.pump(Duration::from_millis(40)).unwrap()
        {
            done = update.state == "done";
        }
        if !done {
            client.capture_once().unwrap();
        }
    }
    assert!(
        done,
        "response={response} results={:?} log={:?}",
        client.results, client.log
    );
    assert!(!handles.posted.borrow().is_empty());
    let status = control.handle(&json!({"op": "task_status", "id": id}));
    assert_eq!(status["value"]["state"], "done", "{status}");
    assert_eq!(status["value"]["outcome"], "completed", "{status}");
    let posted_before = handles.posted.borrow().len();
    let risky = control.handle(&json!({
        "op": "run_task",
        "text": "press alt+f4",
        "mode": "background"
    }));
    let risky_id = risky["value"]["task_id"].as_u64().unwrap();
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut done = false;
    while Instant::now() < deadline && !done {
        if let Some(BrainEvent::TaskUpdated(update)) =
            client.pump(Duration::from_millis(40)).unwrap()
        {
            done = update.state == "done";
        }
        if !done {
            client.capture_once().unwrap();
        }
    }
    assert!(done, "risky={risky} results={:?}", client.results);
    let status = control.handle(&json!({"op": "task_status", "id": risky_id}));
    assert_eq!(status["value"]["outcome"], "needs_input", "{status}");
    assert_eq!(handles.posted.borrow().len(), posted_before);
    drop(client);
    brain.join().unwrap().unwrap();
}

#[test]
fn instant_command_uses_fake_uia_without_a_model_and_guide_never_posts() {
    let (local, root) = local_state("instant");
    let calls = Arc::new(AtomicUsize::new(0));
    let (mut harness, _handle) = Harness::start_local(
        Mode::Guide,
        Box::new(CountingPlanner(calls.clone())),
        EchoSettings::default(),
        local,
    )
    .unwrap();
    harness.handles.tree.borrow_mut().push(AxNode {
        role: "button".into(),
        title: Some("Inbox".into()),
        enabled: true,
        owner: Some(APP),
        rect: [600, 300, 100, 40],
        ..Default::default()
    });
    run_task(&mut harness, "open inbox", &["done"]);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert!(harness.handles.posted.borrow().is_empty());
    assert!(
        harness
            .client()
            .said
            .iter()
            .any(|text| text.contains("Guide: press #1")),
        "{:?}",
        harness.client().said
    );
    harness.close();
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn finished_task_macro_replays_without_a_model_and_history_can_be_forgotten() {
    let (local, root) = local_state("macro");
    let (planner, contexts) = ScriptedPlanner::new(vec![
        Ok("press ctrl+t".into()),
        Ok("done \"finished\"".into()),
    ]);
    let (mut harness, handle) = Harness::start_local(
        Mode::Background,
        Box::new(planner),
        EchoSettings::default(),
        local,
    )
    .unwrap();
    run_task(&mut harness, "open a tab", &["done"]);
    let mut control = Brain::with_session(Box::new(LinesPlanner), handle.clone());
    let saved = save_macro(&mut control, 1, "tab macro");
    assert_eq!(saved["value"]["steps"], 1, "{saved}");
    let model_calls = contexts.lock().unwrap().len();
    assert_eq!(model_calls, 2);

    let response = control.handle(&json!({
        "op": "run_task",
        "text": "macro:tab macro",
        "macro": "tab macro",
        "mode": "background"
    }));
    let id = response["value"]["task_id"].as_u64().unwrap();
    wait_task_id(&mut harness, id, "done");
    assert_eq!(contexts.lock().unwrap().len(), model_calls);
    let status = control.handle(&json!({"op": "task_status", "id": id}));
    assert_eq!(status["value"]["outcome"], "completed", "{status}");

    let deadline = Instant::now() + Duration::from_secs(2);
    let mut history = control.handle(&json!({"op": "history"}));
    while history["value"].as_array().map_or(0, Vec::len) != 2 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
        history = control.handle(&json!({"op": "history"}));
    }
    assert_eq!(history["value"].as_array().unwrap().len(), 2, "{history}");
    let forgotten = control.handle(&json!({"op": "forget_history"}));
    assert_eq!(forgotten["value"]["forgotten"], true);
    assert_eq!(
        control.handle(&json!({"op": "history"}))["value"]
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert!(root.join("macros.json").exists());
    assert!(
        control.handle(&json!({"op": "save_macro", "id": 1, "name": "forgotten"}))["error"]
            .as_str()
            .unwrap()
            .contains("unknown finished task")
    );
    harness.close();
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn risky_macro_replay_asks_again_and_denial_posts_nothing() {
    let (local, root) = local_state("risky-macro");
    let (planner, contexts) = ScriptedPlanner::new(vec![
        Ok("press alt+f4".into()),
        Ok("done \"finished\"".into()),
    ]);
    let (mut harness, handle) = Harness::start_local(
        Mode::Background,
        Box::new(planner),
        EchoSettings::default(),
        local,
    )
    .unwrap();
    let confirmer = FakeConfirmer::default();
    confirmer
        .script
        .borrow_mut()
        .push(Some(ConfirmAnswer::Approved));
    let asked = confirmer.asked.clone();
    harness.client().set_confirmer(Box::new(confirmer));
    run_task(&mut harness, "close this", &["done"]);
    assert_eq!(asked.borrow().len(), 1);
    let mut control = Brain::with_session(Box::new(LinesPlanner), handle.clone());
    save_macro(&mut control, 1, "risky macro");
    let model_calls = contexts.lock().unwrap().len();
    let posted_before = harness.handles.posted.borrow().len();
    assert!(std::fs::read_to_string(root.join("macros.json"))
        .unwrap()
        .contains("\"require_confirm\": true"));

    let response = control.handle(&json!({
        "op": "run_task",
        "text": "macro:risky macro",
        "macro": "risky macro",
        "mode": "background"
    }));
    let id = response["value"]["task_id"].as_u64().unwrap();
    let deadline = Instant::now() + Duration::from_secs(4);
    while asked.borrow().len() < 2 && Instant::now() < deadline {
        let _ = harness.client().pump(Duration::from_millis(40)).unwrap();
        harness.client().capture_once().unwrap();
    }
    assert_eq!(asked.borrow().len(), 2);
    assert_eq!(harness.handles.posted.borrow().len(), posted_before);
    let pending = harness.client().pending_confirms();
    assert_eq!(pending.len(), 1);
    harness
        .client()
        .answer_confirm(&pending[0], false, "fake-user")
        .unwrap();
    wait_task_id(&mut harness, id, "done");
    let status = control.handle(&json!({"op": "task_status", "id": id}));
    assert_eq!(status["value"]["outcome"], "needs_input", "{status}");
    assert_eq!(harness.handles.posted.borrow().len(), posted_before);
    assert_eq!(contexts.lock().unwrap().len(), model_calls);
    harness.close();
    std::fs::remove_dir_all(root).unwrap();
}
