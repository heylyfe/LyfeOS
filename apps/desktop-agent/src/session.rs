use crate::settings::EchoSettings;
use crate::speed::{FinishedTask, LocalState, RecordedStep};
use crate::uia::{ElementExpectation, ScreenFingerprint, UiaCache};
use crate::vision::VisionResolver;
use crate::{
    check_lines_with_context, parse_line_with_context, Checked, PlanContext, PlanDirective,
    Planner, PlannerConfig,
};
use freefall_client_core::media::{self, MediaKind};
use freefall_client_core::owner::{self, OwnerToken, Role};
use freefall_client_core::protocol::brain::{self, ClientEvent, Incoming as ClientIncoming};
use freefall_client_core::protocol::{self, ev, Mode as ClientMode};
use freefall_client_core::transport::{Incoming, Transport};
use freefall_lines::elements::ElementStore;
use freefall_lines::{Command, Parsed};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tungstenite::protocol::Role as WsRole;
use tungstenite::{Message, WebSocket};

pub const DEFAULT_SESSION_PORT: u16 = 8765;
pub const MAX_TURNS: usize = 6;
const MAX_FRAME_BYTES: usize = 8 * 1024 * 1024;
const MAX_TEXT_BYTES: usize = 1024 * 1024;
const POLL_INTERVAL: Duration = Duration::from_millis(20);
static NEXT_SESSION_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Default)]
pub struct SessionHandle {
    inner: Arc<Mutex<Hub>>,
    local: Option<LocalState>,
}

#[derive(Default)]
struct Hub {
    sender: Option<Sender<ControlTask>>,
    tasks: BTreeMap<u64, Value>,
}

struct ControlTask {
    text: String,
    mode: crate::Mode,
    stop: bool,
    reply: Sender<Result<Value, String>>,
}

impl SessionHandle {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_local_state(local: LocalState) -> Self {
        Self {
            inner: Arc::new(Mutex::new(Hub::default())),
            local: Some(local),
        }
    }

    fn wrap_planner(&self, planner: Box<dyn Planner>) -> Box<dyn Planner> {
        match &self.local {
            Some(local) => Box::new(crate::SpeedPlanner::new(planner, local.clone())),
            None => planner,
        }
    }

    fn local(&self) -> Result<LocalState, String> {
        self.local
            .clone()
            .ok_or_else(|| "local Echo history is not enabled for this session".to_string())
    }

    pub fn save_macro(&self, id: u64, name: &str) -> Result<Value, String> {
        let macro_value = self.local()?.save_macro(id, name)?;
        Ok(json!({
            "name": macro_value.name,
            "task": macro_value.task,
            "steps": macro_value.steps.len(),
        }))
    }

    pub fn history(&self) -> Result<Value, String> {
        Ok(crate::speed::history_value(&self.local()?.history()?))
    }

    pub fn forget_history(&self) -> Result<Value, String> {
        self.local()?.forget_history()?;
        if let Ok(mut hub) = self.inner.lock() {
            hub.tasks.clear();
        }
        Ok(json!({ "forgotten": true }))
    }

    pub fn run_task(&self, text: &str, mode: crate::Mode) -> Result<Value, String> {
        let sender = self
            .inner
            .lock()
            .map_err(|_| "Echo session lock failed".to_string())?
            .sender
            .clone()
            .ok_or_else(|| "Echo is not connected to a session".to_string())?;
        let (reply, response) = channel();
        sender
            .send(ControlTask {
                text: text.to_string(),
                mode,
                stop: false,
                reply,
            })
            .map_err(|_| "Echo session is no longer connected".to_string())?;
        response
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "Echo did not accept the control task".to_string())?
    }

    pub fn stop(&self) -> Result<Value, String> {
        let sender = self
            .inner
            .lock()
            .map_err(|_| "Echo session lock failed".to_string())?
            .sender
            .clone()
            .ok_or_else(|| "Echo is not connected to a session".to_string())?;
        let (reply, response) = channel();
        sender
            .send(ControlTask {
                text: String::new(),
                mode: crate::Mode::Guide,
                stop: true,
                reply,
            })
            .map_err(|_| "Echo session is no longer connected".to_string())?;
        response
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "Echo did not stop the control task".to_string())?
    }

    pub fn task_status(&self, id: u64) -> Option<Value> {
        self.inner.lock().ok()?.tasks.get(&id).cloned()
    }

    pub fn tasks(&self) -> Vec<Value> {
        self.inner
            .lock()
            .map(|hub| hub.tasks.values().cloned().collect())
            .unwrap_or_default()
    }

    fn register(&self, sender: Sender<ControlTask>) -> Result<(), String> {
        let mut hub = self
            .inner
            .lock()
            .map_err(|_| "Echo session lock failed".to_string())?;
        if hub.sender.is_some() {
            return Err("another Echo session is already connected".into());
        }
        hub.tasks.clear();
        hub.sender = Some(sender);
        Ok(())
    }

    fn clear(&self) {
        if let Ok(mut hub) = self.inner.lock() {
            hub.sender = None;
        }
    }

    fn update(&self, value: Value) {
        if let Ok(mut hub) = self.inner.lock() {
            if let Some(id) = value.get("task_id").and_then(Value::as_u64) {
                hub.tasks.insert(id, value);
            }
        }
    }
}

struct ControlChannel {
    handle: SessionHandle,
    sender: Sender<ControlTask>,
    receiver: Receiver<ControlTask>,
    registered: bool,
}

pub fn bind(port: u16) -> Result<TcpListener, String> {
    TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, port)).map_err(|error| {
        format!("could not bind Echo session listener on 127.0.0.1:{port}: {error}")
    })
}

pub fn serve(
    listener: TcpListener,
    config: PlannerConfig,
    settings: EchoSettings,
) -> Result<(), String> {
    serve_inner(listener, config, settings, None)
}

pub fn serve_with_handle(
    listener: TcpListener,
    config: PlannerConfig,
    settings: EchoSettings,
    handle: SessionHandle,
) -> Result<(), String> {
    serve_inner(listener, config, settings, Some(handle))
}

fn serve_inner(
    listener: TcpListener,
    config: PlannerConfig,
    settings: EchoSettings,
    handle: Option<SessionHandle>,
) -> Result<(), String> {
    let owner_token = OwnerToken::from_env();
    for stream in listener.incoming() {
        let stream = stream.map_err(|error| error.to_string())?;
        let config = config.clone();
        let owner_token = owner_token.clone();
        let handle = handle.clone();
        std::thread::spawn(move || {
            let result = serve_connection(stream, config, settings, owner_token, handle);
            if let Err(error) = result {
                eprintln!("Echo session ended: {error}");
            }
        });
    }
    Ok(())
}

fn serve_connection(
    stream: TcpStream,
    config: PlannerConfig,
    settings: EchoSettings,
    owner_token: Option<OwnerToken>,
    handle: Option<SessionHandle>,
) -> Result<(), String> {
    let planner = config.build()?;
    let vision = crate::vision::build(&config)?;
    serve_one_inner(stream, planner, vision, settings, owner_token, handle)
}

pub fn serve_one(
    stream: TcpStream,
    planner: Box<dyn Planner>,
    settings: EchoSettings,
    owner_token: Option<OwnerToken>,
) -> Result<(), String> {
    serve_one_inner(stream, planner, None, settings, owner_token, None)
}

pub fn serve_one_with_handle(
    stream: TcpStream,
    planner: Box<dyn Planner>,
    settings: EchoSettings,
    owner_token: Option<OwnerToken>,
    handle: SessionHandle,
) -> Result<(), String> {
    serve_one_inner(stream, planner, None, settings, owner_token, Some(handle))
}

fn serve_one_inner(
    stream: TcpStream,
    planner: Box<dyn Planner>,
    vision: Option<Box<dyn VisionResolver>>,
    settings: EchoSettings,
    owner_token: Option<OwnerToken>,
    handle: Option<SessionHandle>,
) -> Result<(), String> {
    let transport = ServerTransport::accept(stream)?;
    match handle {
        Some(handle) => Session::with_handle_and_vision(
            transport,
            planner,
            vision,
            settings,
            owner_token,
            handle,
        )
        .run(),
        None => Session::with_vision(transport, planner, vision, settings, owner_token).run(),
    }
}

pub struct Session<T: Transport> {
    transport: T,
    planner: Option<Box<dyn Planner>>,
    vision: Option<Box<dyn VisionResolver>>,
    uia_cache: UiaCache,
    planner_rx: Option<Receiver<PlannerOutcome>>,
    planner_job: Option<JoinHandle<()>>,
    settings: EchoSettings,
    owner_token: Option<OwnerToken>,
    session_id: Option<String>,
    mode: ClientMode,
    started: Instant,
    event_id: u64,
    command_id: u64,
    task_id: u64,
    task: Option<Task>,
    frame: Option<Frame>,
    elements: ElementStore,
    control: Option<ControlChannel>,
}

struct PlannerOutcome {
    task_id: u64,
    result: Result<PlannedReply, String>,
    planner: Box<dyn Planner>,
    vision: Option<Box<dyn VisionResolver>>,
    uia_cache: UiaCache,
}

struct PlannedReply {
    directive: PlanDirective,
    lines: String,
    context: PlanContext,
}

struct Task {
    id: u64,
    text: String,
    title: String,
    turn: usize,
    queue: VecDeque<PlannedLine>,
    awaiting: Option<String>,
    confirm: Option<PendingConfirm>,
    waiting_frame: bool,
    planning_frame: Option<u32>,
    history: Vec<String>,
    notes: Vec<String>,
    saw_command: bool,
    needs_input: bool,
    records: Vec<RecordedStep>,
    macroable: bool,
}

struct PlannedLine {
    checked: Checked,
    command: Option<Command>,
    approved: bool,
    prepared: Option<protocol::WireCommand>,
    source_line: String,
    recordable: bool,
    force_confirm: bool,
    defer_turn: bool,
}

struct PendingConfirm {
    id: String,
    line: PlannedLine,
}

#[derive(Clone, Default)]
struct Frame {
    seq: u32,
    width: Option<u32>,
    height: Option<u32>,
    display: Option<u32>,
    window: Option<String>,
    jpeg: Option<Vec<u8>>,
}

impl<T: Transport> Session<T> {
    pub fn new(
        transport: T,
        planner: Box<dyn Planner>,
        settings: EchoSettings,
        owner_token: Option<OwnerToken>,
    ) -> Self {
        Self::new_inner(transport, planner, None, settings, owner_token, None)
    }

    pub fn with_vision(
        transport: T,
        planner: Box<dyn Planner>,
        vision: Option<Box<dyn VisionResolver>>,
        settings: EchoSettings,
        owner_token: Option<OwnerToken>,
    ) -> Self {
        Self::new_inner(transport, planner, vision, settings, owner_token, None)
    }

    pub fn with_handle(
        transport: T,
        planner: Box<dyn Planner>,
        settings: EchoSettings,
        owner_token: Option<OwnerToken>,
        handle: SessionHandle,
    ) -> Self {
        let planner = handle.wrap_planner(planner);
        Self::new_inner(
            transport,
            planner,
            None,
            settings,
            owner_token,
            Some(handle),
        )
    }

    fn with_handle_and_vision(
        transport: T,
        planner: Box<dyn Planner>,
        vision: Option<Box<dyn VisionResolver>>,
        settings: EchoSettings,
        owner_token: Option<OwnerToken>,
        handle: SessionHandle,
    ) -> Self {
        let planner = handle.wrap_planner(planner);
        Self::new_inner(
            transport,
            planner,
            vision,
            settings,
            owner_token,
            Some(handle),
        )
    }

    fn new_inner(
        transport: T,
        planner: Box<dyn Planner>,
        vision: Option<Box<dyn VisionResolver>>,
        settings: EchoSettings,
        owner_token: Option<OwnerToken>,
        handle: Option<SessionHandle>,
    ) -> Self {
        let control = handle.map(|handle| {
            let (sender, receiver) = channel();
            ControlChannel {
                handle,
                sender,
                receiver,
                registered: false,
            }
        });
        Self {
            transport,
            planner: Some(planner),
            vision,
            uia_cache: UiaCache::default(),
            planner_rx: None,
            planner_job: None,
            settings,
            owner_token,
            session_id: None,
            mode: ClientMode::Guide,
            started: Instant::now(),
            event_id: 0,
            command_id: 0,
            task_id: 0,
            task: None,
            frame: None,
            elements: ElementStore::default(),
            control,
        }
    }

    pub fn run(mut self) -> Result<(), String> {
        let result = self.run_inner();
        if self.task.is_some() {
            let _ = self.finish_task("stopped", Some("session closed".into()));
        }
        result
    }

    fn run_inner(&mut self) -> Result<(), String> {
        loop {
            self.poll_control()?;
            self.poll_planner()?;
            match self.transport.recv(POLL_INTERVAL) {
                Ok(Some(Incoming::Text(text))) => {
                    if text.len() > MAX_TEXT_BYTES {
                        self.send_error("bad_request", "client event is too large")?;
                        continue;
                    }
                    let incoming = match ClientIncoming::parse(&text) {
                        Ok(incoming) => incoming,
                        Err(error) => {
                            self.send_error("bad_request", &error)?;
                            continue;
                        }
                    };
                    if !self.handle(incoming)? {
                        return Ok(());
                    }
                }
                Ok(Some(Incoming::Binary(bytes))) => self.handle_binary(&bytes)?,
                Ok(Some(Incoming::Closed)) => return Ok(()),
                Ok(None) => {}
                Err(error) => return Err(error),
            }
        }
    }

    fn handle(&mut self, incoming: ClientIncoming) -> Result<bool, String> {
        if self.session_id.is_none() {
            let ClientEvent::SessionCreate(create) = incoming.event else {
                self.send_error("bad_request", "session.create must be first")?;
                return Ok(false);
            };
            return self.create_session(create).map(|_| true);
        }
        match incoming.event {
            ClientEvent::SessionCreate(_) => {
                self.send_error("bad_request", "session.create was already received")?;
                Ok(false)
            }
            ClientEvent::InputTextAppend(input) => {
                self.start_task(&input.text)?;
                Ok(true)
            }
            ClientEvent::FrameMeta(meta) => {
                self.handle_frame_meta(meta)?;
                Ok(true)
            }
            ClientEvent::AxElements(elements) => {
                self.handle_elements(elements)?;
                Ok(true)
            }
            ClientEvent::CommandResults(results) => {
                self.handle_results(results.results)?;
                Ok(true)
            }
            ClientEvent::InputNack(_) => {
                self.finish_task("stopped", Some("stopped by the client".into()))?;
                Ok(true)
            }
            ClientEvent::TaskDismiss(action) => {
                if self.task_matches(&action.task_id) {
                    self.finish_task("stopped", Some("dismissed by the user".into()))?;
                }
                Ok(true)
            }
            ClientEvent::TaskFinish(action) => {
                if self.task_matches(&action.task_id) {
                    self.finish_task("done", Some("finished by the client".into()))?;
                }
                Ok(true)
            }
            ClientEvent::ConfirmReply(reply) => {
                self.handle_confirm_reply(reply)?;
                Ok(true)
            }
            ClientEvent::ClientState(_) | ClientEvent::TaskActivate(_) => Ok(true),
            ClientEvent::LiveStart(_)
            | ClientEvent::LiveStop
            | ClientEvent::LiveText(_)
            | ClientEvent::LiveCancelTurn
            | ClientEvent::LiveUndo(_)
            | ClientEvent::InputAudioEnd => {
                self.send_error(
                    "unsupported",
                    "Echo live voice is unsupported; use the JARVIS host for phase 5 voice",
                )?;
                Ok(true)
            }
            ClientEvent::CropResult(_)
            | ClientEvent::AxResult(_)
            | ClientEvent::MemorySet(_)
            | ClientEvent::RoutinesSet(_)
            | ClientEvent::AnswerInsert(_)
            | ClientEvent::DrawEvent(_) => Ok(true),
        }
    }

    fn create_session(&mut self, create: brain::SessionCreate) -> Result<(), String> {
        if create.mode == ClientMode::Drive
            && (!self.settings.drive_enabled || create.drive_consent != Some(true))
        {
            self.send_error(
                "drive_consent",
                "Drive requires echo.drive_enabled in Settings and explicit session consent",
            )?;
            return Err("Drive consent refused".into());
        }
        if create.mode == ClientMode::Background && create.target_app.is_none() {
            self.send_error("bad_request", "Background requires a bound target app")?;
            return Err("Background target refused".into());
        }
        let owner_proof = match (&self.owner_token, create.owner_nonce, create.owner_proof) {
            (Some(token), Some(nonce), Some(proof)) => {
                let expected = owner::proof(token.secret(), Role::App, &nonce);
                if !owner::matches(&proof, &expected) {
                    self.send_error("unauthorized", "owner proof did not match")?;
                    return Err("owner proof refused".into());
                }
                Some(owner::proof(token.secret(), Role::Brain, &nonce))
            }
            (None, None, None) => None,
            _ => {
                self.send_error("unauthorized", "owner proof is required for this brain")?;
                return Err("owner proof refused".into());
            }
        };
        self.mode = create.mode;
        let id = NEXT_SESSION_ID.fetch_add(1, Ordering::Relaxed);
        self.session_id = Some(format!("s_{}_{}", std::process::id(), id));
        self.send(
            ev::SESSION_CREATED,
            &protocol::SessionCreated {
                session: self.session_id.clone().unwrap_or_default(),
                brain: "desktop-agent/0.3".into(),
                provider: None,
                decider: None,
                stt: None,
                voice_local: None,
                owner_proof,
            },
        )?;
        self.set_label("Listening", Some("Esc twice to stop"))?;
        if let Some(control) = &mut self.control {
            if let Err(error) = control.handle.register(control.sender.clone()) {
                self.send_error("busy", &error)?;
                return Err(error);
            }
            control.registered = true;
        }
        Ok(())
    }

    fn start_task(&mut self, text: &str) -> Result<(), String> {
        match self.begin_task(text) {
            Ok(_) => Ok(()),
            Err(error) => self.send_error("bad_request", &error),
        }
    }

    fn begin_task(&mut self, text: &str) -> Result<Value, String> {
        let text = text.trim();
        if text.is_empty() || text.len() > 64 * 1024 {
            return Err("task text must be non-empty and at most 64 KiB".into());
        }
        if self.task.is_some() || self.planner.is_none() {
            return Err("Echo is already running a task".into());
        }
        self.task_id += 1;
        let id = self.task_id;
        let title = text
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(80)
            .collect::<String>();
        self.task = Some(Task {
            id,
            text: text.to_string(),
            title: title.clone(),
            turn: 1,
            queue: VecDeque::new(),
            awaiting: None,
            confirm: None,
            waiting_frame: false,
            planning_frame: None,
            history: Vec::new(),
            notes: Vec::new(),
            saw_command: false,
            needs_input: false,
            records: Vec::new(),
            macroable: true,
        });
        self.send_task_update("running", None)?;
        self.acting_label()?;
        if let Err(error) = self.begin_planning() {
            let _ = self.finish_needs_input(error.clone());
            return Err(error);
        }
        Ok(json!({
            "task_id": id,
            "title": title,
            "state": "running",
            "notes": [],
            "origin": "model",
            "outcome": Value::Null,
        }))
    }

    fn poll_control(&mut self) -> Result<(), String> {
        let command = match self.control.as_ref() {
            Some(control) => control.receiver.try_recv().ok(),
            None => None,
        };
        let Some(command) = command else {
            return Ok(());
        };
        let matches = match command.mode {
            crate::Mode::DryRun => self.mode == ClientMode::DryRun,
            crate::Mode::Background => self.mode == ClientMode::Background,
            crate::Mode::Guide => self.mode == ClientMode::Guide,
            crate::Mode::Drive => false,
        };
        let result = if command.stop {
            self.finish_task("stopped", Some("stopped from the control port".into()))
                .map(|_| json!({ "stopped": true }))
        } else if matches {
            self.begin_task(&command.text)
        } else {
            Err("the connected Echo session is in a different mode".into())
        };
        let _ = command.reply.send(result);
        Ok(())
    }

    fn begin_planning(&mut self) -> Result<(), String> {
        let Some(task) = self.task.as_ref() else {
            return Ok(());
        };
        if task.turn > MAX_TURNS {
            return self.finish_needs_input("planner turn limit reached".into());
        }
        let (id, text, turn, history) = {
            let task = self.task.as_ref().unwrap();
            (task.id, task.text.clone(), task.turn, task.history.clone())
        };
        let context = self.make_context(turn, &history);
        let Some(mut planner) = self.planner.take() else {
            self.send_error("busy", "the previous planner is still stopping")?;
            return Ok(());
        };
        let mut vision = self.vision.take();
        let mut uia_cache = std::mem::take(&mut self.uia_cache);
        if let Some(task) = self.task.as_mut() {
            task.planning_frame = self.frame.as_ref().map(|frame| frame.seq);
            task.waiting_frame = false;
        }
        let (tx, rx) = channel();
        let job = std::thread::Builder::new()
            .name(format!("echo-planner-{id}"))
            .spawn(move || {
                let result = match planner.plan_directive(&text, &context) {
                    Ok(directive) => {
                        let resolved = if directive.allow_vision {
                            match vision.as_mut() {
                                Some(resolver) => crate::vision::resolve_named_clicks_with_cache(
                                    &directive.lines,
                                    &context,
                                    Some(&mut **resolver),
                                    &mut uia_cache,
                                ),
                                None => crate::vision::resolve_named_clicks_with_cache(
                                    &directive.lines,
                                    &context,
                                    None,
                                    &mut uia_cache,
                                ),
                            }
                        } else {
                            crate::vision::resolve_named_clicks_with_cache(
                                &directive.lines,
                                &context,
                                None,
                                &mut uia_cache,
                            )
                        };
                        resolved.map(|lines| PlannedReply {
                            directive,
                            lines,
                            context,
                        })
                    }
                    Err(error) => Err(error),
                };
                let _ = tx.send(PlannerOutcome {
                    task_id: id,
                    result,
                    planner,
                    vision,
                    uia_cache,
                });
            })
            .map_err(|error| format!("could not start planner worker: {error}"))?;
        self.planner_rx = Some(rx);
        self.planner_job = Some(job);
        Ok(())
    }

    fn poll_planner(&mut self) -> Result<(), String> {
        let outcome = match self.planner_rx.as_ref() {
            Some(rx) => match rx.try_recv() {
                Ok(outcome) => Some(outcome),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => {
                    self.planner_rx = None;
                    if let Some(job) = self.planner_job.take() {
                        let _ = job.join();
                    }
                    self.planner = None;
                    self.vision = None;
                    self.uia_cache = UiaCache::default();
                    self.finish_needs_input("planner worker stopped".into())?;
                    None
                }
            },
            None => None,
        };
        let Some(outcome) = outcome else {
            return Ok(());
        };
        self.planner_rx = None;
        if let Some(job) = self.planner_job.take() {
            let _ = job.join();
        }
        let PlannerOutcome {
            task_id,
            result,
            planner,
            vision,
            uia_cache,
        } = outcome;
        self.planner = Some(planner);
        self.vision = vision;
        self.uia_cache = uia_cache;
        if self.task.as_ref().map(|task| task.id) != Some(task_id) {
            return Ok(());
        }
        match result {
            Ok(reply) => self.accept_reply(reply),
            Err(error) => {
                self.say(&error)?;
                self.finish_needs_input(error)
            }
        }
    }

    fn accept_reply(&mut self, reply: PlannedReply) -> Result<(), String> {
        let PlannedReply {
            directive,
            lines,
            context,
        } = reply;
        let checked = check_lines_with_context(&lines, Some(&context));
        if checked.is_empty() {
            self.say("The planner returned no command lines.")?;
            return self.finish_needs_input("planner returned no command lines".into());
        }
        let source_lines = directive
            .source_lines
            .as_deref()
            .unwrap_or(&directive.lines);
        let sources = source_lines.split('\n').collect::<Vec<_>>();
        let aligned = sources.len() == checked.len();
        let queue = checked
            .into_iter()
            .enumerate()
            .map(|(index, checked)| {
                let command =
                    match parse_line_with_context(&checked.line, index as i64, Some(&context)) {
                        Some(Parsed::Command(command)) => Some(command),
                        _ => None,
                    };
                PlannedLine {
                    source_line: if aligned {
                        sources[index].to_string()
                    } else {
                        checked.line.clone()
                    },
                    recordable: aligned,
                    force_confirm: directive.force_confirm,
                    defer_turn: directive.defer_turn,
                    checked,
                    command,
                    approved: false,
                    prepared: None,
                }
            })
            .collect::<VecDeque<_>>();
        if let Some(task) = self.task.as_mut() {
            task.notes.extend(
                queue
                    .iter()
                    .map(|line| format!("{}: {}", line.checked.verdict, line.checked.line)),
            );
            task.macroable &= aligned;
            task.queue = queue;
        }
        self.drive_queue()
    }

    fn drive_queue(&mut self) -> Result<(), String> {
        loop {
            let Some(task) = self.task.as_ref() else {
                return Ok(());
            };
            if task.awaiting.is_some() || task.confirm.is_some() || task.waiting_frame {
                return Ok(());
            }
            let next = self.task.as_mut().and_then(|task| task.queue.pop_front());
            let Some(mut line) = next else {
                let saw_command = self.task.as_ref().is_some_and(|task| task.saw_command);
                if saw_command {
                    if let Some(task) = self.task.as_mut() {
                        task.waiting_frame = true;
                    }
                    return Ok(());
                }
                return self.finish_task("done", None);
            };
            if (line.checked.verdict == "confirm" || line.force_confirm) && !line.approved {
                return self.ask_confirmation(line);
            }
            if matches!(line.checked.verdict, "deny" | "rejected") {
                let message = format!("Blocked: {} ({})", line.checked.line, line.checked.reason);
                self.say(&message)?;
                return self.finish_needs_input(message);
            }
            if line.command.is_none() {
                let message = format!("Rejected: {} ({})", line.checked.line, line.checked.reason);
                self.say(&message)?;
                return self.finish_needs_input(message);
            }
            self.dispatch_allowed(&mut line)?;
            if self.task.is_none() {
                return Ok(());
            }
        }
    }

    fn dispatch_allowed(&mut self, line: &mut PlannedLine) -> Result<(), String> {
        let command = line.command.clone().ok_or("missing parsed command")?;
        let verb = command.verb.as_str();
        let text = command
            .args
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        match verb {
            "say" => {
                self.say(&text)?;
                return Ok(());
            }
            "done" => {
                if !text.trim().is_empty() {
                    self.say(&text)?;
                }
                return self.finish_task("done", Some(text));
            }
            "note" | "task" => return Ok(()),
            _ => {}
        }
        let context = self
            .task
            .as_ref()
            .map_or_else(PlanContext::default, |task| {
                self.make_context(task.turn, &task.history)
            });
        let record = RecordedStep {
            line: line.source_line.clone(),
            target: ElementExpectation::from_command(&command),
            screen: ScreenFingerprint::capture(&context),
            verdict: line.checked.verdict.to_string(),
            require_confirm: self.mode == ClientMode::Drive
                || line.force_confirm
                || line.checked.verdict == "confirm",
        };
        if let Some(task) = self.task.as_mut() {
            if line.recordable {
                task.records.push(record);
            } else {
                task.macroable = false;
            }
        }
        let wire_line = wire_line(&command);
        if self.mode == ClientMode::Guide && matches!(verb, "point_at" | "el_point") {
            if let Some(target) = command_target(&command) {
                let label = command
                    .args
                    .get("label")
                    .and_then(Value::as_str)
                    .unwrap_or(&text);
                self.draw_note(target.x, target.y, label)?;
            }
            self.say(&format!("Guide: {wire_line}"))?;
            if line.defer_turn {
                if let Some(task) = self.task.as_mut() {
                    task.waiting_frame = true;
                }
            }
            return Ok(());
        }
        let is_draw = freefall_lines::draw::is_draw_verb(verb);
        let acts = freefall_client_core::lines::parse(&wire_line)
            .map(|parsed| parsed.posts_input())
            .unwrap_or(true)
            && !is_draw;
        if self.mode == ClientMode::Guide && acts {
            self.say(&format!("Guide: {wire_line}"))?;
            if let Some(target) = command_target(&command) {
                let label = command
                    .args
                    .get("label")
                    .and_then(Value::as_str)
                    .unwrap_or(&text);
                self.draw_note(target.x, target.y, label)?;
            }
            if line.defer_turn {
                if let Some(task) = self.task.as_mut() {
                    task.waiting_frame = true;
                }
            }
            return Ok(());
        }
        let wire = match line.prepared.take() {
            Some(wire) => wire,
            None => {
                let id = self.next_command_id();
                self.make_wire(line, &id)?
            }
        };
        self.send(
            ev::COMMANDS,
            &protocol::Commands {
                cmds: vec![wire.clone()],
                frame_seq: wire.frame_seq,
            },
        )?;
        if let Some(task) = self.task.as_mut() {
            task.awaiting = Some(wire.cmd_id);
            task.saw_command = true;
        }
        Ok(())
    }

    fn ask_confirmation(&mut self, mut line: PlannedLine) -> Result<(), String> {
        let id = self.next_command_id();
        let wire = self.make_wire(&line, &id)?;
        line.prepared = Some(wire.clone());
        let confirm_id = format!("confirm_{id}");
        let reason = if line.force_confirm && line.checked.reason.is_empty() {
            "replay requires explicit approval"
        } else {
            &line.checked.reason
        };
        let summary = format!("{} — {}", line.checked.line, reason);
        if let Some(task) = self.task.as_mut() {
            task.confirm = Some(PendingConfirm {
                id: confirm_id.clone(),
                line,
            });
        }
        self.send(
            ev::CONFIRM_REQUEST,
            &protocol::ConfirmRequest {
                confirm_id,
                cmd_id: Some(wire.cmd_id),
                summary,
                countdown_s: 10.0,
            },
        )
    }

    fn handle_confirm_reply(&mut self, reply: brain::ConfirmReply) -> Result<(), String> {
        let pending = self.task.as_mut().and_then(|task| {
            if task.confirm.as_ref().map(|confirm| confirm.id.as_str())
                == Some(reply.confirm_id.as_str())
            {
                task.confirm.take()
            } else {
                None
            }
        });
        let Some(mut pending) = pending else {
            return Ok(());
        };
        if !reply.approved {
            let message = format!("Not approved: {}", pending.line.checked.line);
            self.say(&message)?;
            return self.finish_needs_input(message);
        }
        pending.line.approved = true;
        if let Some(task) = self.task.as_mut() {
            task.queue.push_front(pending.line);
        }
        self.drive_queue()
    }

    fn handle_results(&mut self, results: Vec<brain::CommandResult>) -> Result<(), String> {
        let mut matched = false;
        for result in results {
            let current = self.task.as_ref().and_then(|task| task.awaiting.as_deref());
            if current != Some(result.cmd_id.as_str()) {
                continue;
            }
            matched = true;
            if let Some(task) = self.task.as_mut() {
                task.awaiting = None;
            }
            let note = match (&result.error, result.ok) {
                (Some(error), _) => format!("{} failed: {error}", result.cmd_id),
                (None, false) => format!("{} failed", result.cmd_id),
                (_, true) => format!("{} ok", result.cmd_id),
            };
            if let Some(task) = self.task.as_mut() {
                task.history.push(note.clone());
                task.notes.push(note.clone());
            }
            if !result.ok {
                self.say(&note)?;
                return self.finish_needs_input(note);
            }
        }
        if matched {
            self.drive_queue()?;
        }
        Ok(())
    }

    fn handle_frame_meta(&mut self, meta: brain::FrameMeta) -> Result<(), String> {
        let Ok(seq) = u32::try_from(meta.seq) else {
            return Ok(());
        };
        let frame = self.frame.get_or_insert_with(|| Frame {
            seq,
            ..Frame::default()
        });
        if frame.seq != seq {
            *frame = Frame {
                seq,
                ..Frame::default()
            };
        }
        frame.width = meta.width;
        frame.height = meta.height;
        frame.display = meta.display;
        frame.window = meta.window;
        let should_plan = self.task.as_ref().is_some_and(|task| {
            task.waiting_frame && task.planning_frame.is_none_or(|previous| seq > previous)
        });
        if should_plan {
            if let Some(task) = self.task.as_mut() {
                task.turn += 1;
            }
            self.begin_planning()?;
        }
        Ok(())
    }

    fn handle_elements(&mut self, elements: brain::AxElements) -> Result<(), String> {
        let value = serde_json::to_value(elements).map_err(|error| error.to_string())?;
        if let Some(object) = value.as_object() {
            if let Err(error) = self.elements.receive(object) {
                self.send_error("bad_elements", error)?;
            }
        }
        Ok(())
    }

    fn handle_binary(&mut self, bytes: &[u8]) -> Result<(), String> {
        if bytes.len() > MAX_FRAME_BYTES + media::HEADER_BYTES {
            self.send_error("bad_request", "screen frame is too large")?;
            return Ok(());
        }
        let Ok((MediaKind::ScreenFrame, _, seq, jpeg)) = media::decode(bytes) else {
            return Ok(());
        };
        if jpeg.len() > MAX_FRAME_BYTES {
            self.send_error("bad_request", "screen frame is too large")?;
            return Ok(());
        }
        let replace = self
            .frame
            .as_ref()
            .map(|frame| frame.seq != seq)
            .unwrap_or(true);
        if replace {
            self.frame = Some(Frame {
                seq,
                jpeg: Some(jpeg.to_vec()),
                ..Frame::default()
            });
        } else if let Some(frame) = self.frame.as_mut() {
            frame.jpeg = Some(jpeg.to_vec());
        }
        Ok(())
    }

    fn make_context(&self, turn: usize, history: &[String]) -> PlanContext {
        let frame = self.frame.as_ref();
        let width = frame.and_then(|frame| frame.width);
        let height = frame.and_then(|frame| frame.height);
        let elements = match (frame, width, height) {
            (Some(frame), Some(width), Some(height)) => self
                .elements
                .for_frame(i64::from(width), i64::from(height))
                .filter(|table| {
                    let current = i64::from(frame.seq);
                    table.frame_seq <= current && current - table.frame_seq <= 8
                })
                .cloned(),
            _ => None,
        };
        PlanContext {
            frame_seq: frame.map(|frame| frame.seq),
            frame_width: width,
            frame_height: height,
            frame_display: frame.and_then(|frame| frame.display),
            frame_window: frame.and_then(|frame| frame.window.clone()),
            frame_jpeg: frame.and_then(|frame| frame.jpeg.clone()),
            elements,
            history: history.to_vec(),
            turn,
            mode: Some(match self.mode {
                ClientMode::DryRun => crate::Mode::DryRun,
                ClientMode::Background => crate::Mode::Background,
                ClientMode::Guide => crate::Mode::Guide,
                ClientMode::Drive => crate::Mode::Drive,
            }),
        }
    }

    fn make_wire(&mut self, line: &PlannedLine, id: &str) -> Result<protocol::WireCommand, String> {
        let command = line.command.as_ref().ok_or("missing parsed command")?;
        let (turn, history) = self
            .task
            .as_ref()
            .map_or((1, Vec::new()), |task| (task.turn, task.history.clone()));
        let context = self.make_context(turn, &history);
        let frame = self.frame.clone().unwrap_or_default();
        let observed_frame_seq = self.frame.as_ref().map(|frame| frame.seq);
        let frame_seq = command
            .args
            .get("table")
            .and_then(Value::as_str)
            .and_then(|table| {
                context
                    .elements
                    .as_ref()
                    .filter(|elements| elements.table == table)
                    .map(|elements| elements.frame_seq)
            })
            .and_then(|seq| u32::try_from(seq).ok())
            .or(observed_frame_seq);
        let mut target = command_target(command);
        if let Some(target) = target.as_mut() {
            target.display = frame.display;
        }
        let element = command_element(command);
        Ok(protocol::WireCommand {
            cmd_id: id.to_string(),
            line: wire_line(command),
            window: frame.window,
            seq: frame_seq,
            frame_seq,
            mode: Some(self.mode),
            target,
            element,
        })
    }

    fn task_matches(&self, id: &brain::TaskId) -> bool {
        self.task.as_ref().is_some_and(|task| match id {
            brain::TaskId::Int(id) => *id == task.id as i64,
            brain::TaskId::Str(id) => id == &task.id.to_string(),
        })
    }

    fn next_command_id(&mut self) -> String {
        self.command_id += 1;
        format!("c_{}", self.command_id)
    }

    fn send_task_update(&mut self, state: &str, note: Option<String>) -> Result<(), String> {
        let Some(task) = self.task.as_ref() else {
            return Ok(());
        };
        let mut notes = task.notes.clone();
        if let Some(note) = note {
            notes.push(note);
        }
        let update = protocol::TaskUpdated {
            task_id: json!(task.id),
            state: state.to_string(),
            title: task.title.clone(),
            notes: Some(Value::Array(notes.into_iter().map(Value::String).collect())),
        };
        let mut value = serde_json::to_value(&update).map_err(|error| error.to_string())?;
        if let Some(object) = value.as_object_mut() {
            object.insert("origin".into(), json!("model"));
            object.insert(
                "outcome".into(),
                match state {
                    "done" if task.needs_input => json!("needs_input"),
                    "done" => json!("completed"),
                    "stopped" => json!("stopped"),
                    _ => Value::Null,
                },
            );
        }
        if let Some(control) = &self.control {
            control.handle.update(value);
        }
        self.send(ev::TASK_UPDATED, &update)
    }

    fn finish_needs_input(&mut self, note: String) -> Result<(), String> {
        if let Some(task) = self.task.as_mut() {
            task.needs_input = true;
        }
        self.finish_task("done", Some(note))
    }

    fn finish_task(&mut self, state: &str, note: Option<String>) -> Result<(), String> {
        if self.task.is_none() {
            return Ok(());
        }
        let outcome = self
            .task
            .as_ref()
            .map_or("unknown", |task| match state {
                "done" if task.needs_input => "needs_input",
                "done" => "completed",
                "stopped" => "stopped",
                _ => "unknown",
            })
            .to_string();
        self.send_task_update(state, note)?;
        if let Some(task) = self.task.take() {
            if let Some(control) = &self.control {
                if let Some(local) = &control.handle.local {
                    let finished = FinishedTask {
                        id: task.id,
                        title: task.title,
                        state: state.to_string(),
                        outcome,
                        mode: self.mode.as_str().to_string(),
                        records: task.records,
                        macroable: task.macroable,
                    };
                    if let Err(error) = local.record_finished(finished) {
                        eprintln!("desktop-agent: could not record Echo history: {error}");
                    }
                }
            }
        }
        self.set_label("Listening", Some("Esc twice to stop"))
    }

    fn acting_label(&mut self) -> Result<(), String> {
        self.set_label("Working", Some("Echo is acting · Esc twice to stop"))?;
        self.set_label("Echo is acting", Some("Esc twice to stop"))
    }

    fn set_label(&mut self, label: &str, detail: Option<&str>) -> Result<(), String> {
        self.send(
            ev::LABEL_UPDATED,
            &protocol::LabelUpdated {
                label: label.to_string(),
                detail: detail.map(str::to_string),
            },
        )
    }

    fn say(&mut self, text: &str) -> Result<(), String> {
        self.send(
            ev::SAY,
            &protocol::Say {
                text: text.to_string(),
            },
        )
    }

    fn draw_note(&mut self, x: f64, y: f64, text: &str) -> Result<(), String> {
        self.send(
            ev::INK_DRAW,
            &json!({
                "shape": "note",
                "params": {"x": x, "y": y, "text": if text.is_empty() { "Guide" } else { text }},
                "ttl_ms": 4000
            }),
        )
    }

    fn send_error(&mut self, code: &str, message: &str) -> Result<(), String> {
        self.send(
            ev::ERROR,
            &protocol::ErrorEvent {
                code: code.to_string(),
                message: message.to_string(),
                speech_fallback: None,
            },
        )
    }

    fn send(&mut self, kind: &str, data: &impl Serialize) -> Result<(), String> {
        self.event_id += 1;
        let text = protocol::encode(
            kind,
            self.session_id.as_deref(),
            self.started.elapsed().as_secs_f64(),
            self.event_id,
            data,
        );
        self.transport.send_text(text)
    }
}

impl<T: Transport> Drop for Session<T> {
    fn drop(&mut self) {
        if let Some(control) = &self.control {
            if control.registered {
                control.handle.clear();
            }
        }
    }
}

fn wire_line(command: &Command) -> String {
    if command.verb == "point_at" {
        let x = command.int("x");
        let y = command.int("y");
        let label = command
            .args
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or("");
        return format!("point {x} {y} {}", freefall_lines::commands::quote(label));
    }
    command.raw.clone()
}

fn command_target(command: &Command) -> Option<protocol::Target> {
    if let (Some(x), Some(y)) = (
        command.args.get("x").and_then(Value::as_f64),
        command.args.get("y").and_then(Value::as_f64),
    ) {
        return Some(protocol::Target {
            x,
            y,
            display: None,
        });
    }
    let element = command.args.get("element")?;
    let x = element.get("x")?.as_f64()?;
    let y = element.get("y")?.as_f64()?;
    let w = element.get("w")?.as_f64()?;
    let h = element.get("h")?.as_f64()?;
    Some(protocol::Target {
        x: x + w / 2.0,
        y: y + h / 2.0,
        display: None,
    })
}

fn command_element(command: &Command) -> Option<protocol::ElementRef> {
    Some(protocol::ElementRef {
        table: command.args.get("table")?.as_str()?.to_string(),
        n: u32::try_from(command.args.get("el")?.as_i64()?).ok()?,
    })
}

fn is_disconnect(error: &tungstenite::Error) -> bool {
    match error {
        tungstenite::Error::ConnectionClosed
        | tungstenite::Error::Protocol(
            tungstenite::error::ProtocolError::ResetWithoutClosingHandshake,
        ) => true,
        tungstenite::Error::Io(error) => matches!(
            error.kind(),
            std::io::ErrorKind::UnexpectedEof
                | std::io::ErrorKind::ConnectionReset
                | std::io::ErrorKind::BrokenPipe
        ),
        _ => false,
    }
}

pub struct ServerTransport {
    writer: WebSocket<TcpStream>,
    socket: TcpStream,
    rx: Receiver<Result<Incoming, String>>,
    close_reason: Arc<Mutex<Option<String>>>,
}

impl ServerTransport {
    fn accept(stream: TcpStream) -> Result<Self, String> {
        let config = tungstenite::protocol::WebSocketConfig::default()
            .max_message_size(Some(MAX_FRAME_BYTES + media::HEADER_BYTES))
            .max_frame_size(Some(MAX_FRAME_BYTES + media::HEADER_BYTES));
        let mut writer = tungstenite::accept_hdr_with_config(
            stream,
            |request: &tungstenite::handshake::server::Request,
             response: tungstenite::handshake::server::Response|
             -> Result<
                tungstenite::handshake::server::Response,
                tungstenite::handshake::server::ErrorResponse,
            > {
                if request.uri().path() == protocol::SESSION_PATH {
                    Ok(response)
                } else {
                    let mut response = tungstenite::handshake::server::ErrorResponse::new(Some(
                        "expected /v1/session".to_string(),
                    ));
                    *response.status_mut() = tungstenite::http::StatusCode::NOT_FOUND;
                    Err(response)
                }
            },
            Some(config),
        )
        .map_err(|error| format!("WebSocket handshake failed: {error}"))?;
        let reader_stream = writer
            .get_mut()
            .try_clone()
            .map_err(|error| error.to_string())?;
        let socket = writer
            .get_mut()
            .try_clone()
            .map_err(|error| error.to_string())?;
        let mut reader = WebSocket::from_raw_socket(reader_stream, WsRole::Server, Some(config));
        let (tx, rx) = std::sync::mpsc::sync_channel(64);
        let close_reason = Arc::new(Mutex::new(None));
        let reader_close_reason = close_reason.clone();
        std::thread::Builder::new()
            .name("echo-session-reader".into())
            .spawn(move || loop {
                match reader.read() {
                    Ok(Message::Text(text)) => {
                        if tx.send(Ok(Incoming::Text(text.to_string()))).is_err() {
                            break;
                        }
                    }
                    Ok(Message::Binary(bytes)) => {
                        if tx
                            .send(Ok(Incoming::Binary(bytes.as_ref().to_vec())))
                            .is_err()
                        {
                            break;
                        }
                    }
                    Ok(Message::Close(frame)) => {
                        if let Ok(mut reason) = reader_close_reason.lock() {
                            *reason = frame.map(|frame| frame.reason.to_string());
                        }
                        let _ = tx.send(Ok(Incoming::Closed));
                        break;
                    }
                    Ok(_) => {}
                    Err(error) if is_disconnect(&error) => {
                        let _ = tx.send(Ok(Incoming::Closed));
                        break;
                    }
                    Err(error) => {
                        let _ = tx.send(Err(error.to_string()));
                        break;
                    }
                }
            })
            .map_err(|error| format!("could not start session reader: {error}"))?;
        Ok(Self {
            writer,
            socket,
            rx,
            close_reason,
        })
    }
}

impl Transport for ServerTransport {
    fn send_text(&mut self, text: String) -> Result<(), String> {
        self.writer
            .send(Message::Text(text.into()))
            .map_err(|error| error.to_string())
    }

    fn send_binary(&mut self, bytes: Vec<u8>) -> Result<(), String> {
        self.writer
            .send(Message::Binary(bytes.into()))
            .map_err(|error| error.to_string())
    }

    fn recv(&mut self, timeout: Duration) -> Result<Option<Incoming>, String> {
        match self.rx.recv_timeout(timeout) {
            Ok(Ok(incoming)) => Ok(Some(incoming)),
            Ok(Err(error)) => Err(error),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => Ok(Some(Incoming::Closed)),
        }
    }

    fn close_reason(&self) -> Option<String> {
        self.close_reason.lock().ok()?.clone()
    }
}

impl Drop for ServerTransport {
    fn drop(&mut self) {
        let _ = self.socket.shutdown(Shutdown::Both);
    }
}
