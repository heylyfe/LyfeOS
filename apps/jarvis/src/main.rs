use std::{
    error::Error,
    io::{self, BufRead, Write},
    path::PathBuf,
    sync::Arc,
};

use jarvis_core::{
    adapters::{
        mock::{MockMonitorPort, MockSearchPort, RecordingLauncher},
        SearchResult,
    },
    model::mock::ScriptedProvider,
    CancelSource, CoreError, ForegroundClass, JarvisCore, ModelRole, ModelSpec,
    PermissionPolicy, ResourceSample, Result, TurnResult,
};
use jarvis_core::tools::ToolAdapters;

#[derive(Default)]
struct Options {
    roots: Vec<PathBuf>,
    demo: bool,
    enable_write: bool,
    enable_launch: bool,
    once: Option<String>,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error}");
        std::process::exit(2);
    }
}

fn run() -> std::result::Result<(), Box<dyn Error>> {
    let Some(options) = parse_options()? else {
        print_usage();
        return Ok(());
    };
    let mut policy = PermissionPolicy::default();
    for root in &options.roots {
        policy.allow_root(root.clone());
    }
    if options.demo || options.enable_write {
        policy.set_write_enabled(true);
    }
    if options.demo || options.enable_launch {
        policy.set_launch_enabled(true);
    }
    let adapters = if options.demo {
        ToolAdapters::new(
            Arc::new(MockSearchPort::new(vec![SearchResult {
                id: "synthetic:report".to_string(),
                title: "Synthetic quarterly report".to_string(),
                subtitle: "Mock Search result; no file exists".to_string(),
                path: None,
                synthetic: true,
            }])),
            Arc::new(MockMonitorPort),
            Arc::new(RecordingLauncher::default()),
        )
    } else {
        ToolAdapters::default()
    };
    let mut builder = JarvisCore::builder()
        .with_policy(policy)
        .with_adapters(adapters);
    if options.demo {
        let (provider, _) = ScriptedProvider::new(vec![
            "{\"type\":\"tool_call\",\"tool\":\"search\",\"arguments\":{\"query\":\"report\",\"limit\":3}}".to_string(),
            "{\"type\":\"response\",\"text\":\"This is a scripted model response. No inference engine is connected.\"}".to_string(),
        ]);
        builder.register_model(
            ModelSpec {
                id: "scripted-demo".to_string(),
                role: ModelRole::Core,
                estimated_private_bytes: 1024 * 1024,
                estimated_dedicated_vram_bytes: 0,
                estimated_shared_vram_bytes: 0,
                context_tokens: 2048,
            },
            Box::new(provider),
        )?;
        builder.set_core_model("scripted-demo")?;
    }
    let mut core = builder.build()?;
    if let Some(input) = options.once {
        let cancel = CancelSource::new();
        match core.handle_text(&input, &cancel.token()) {
            Ok(turn) => print_turn(&turn),
            Err(error) => return Err(Box::new(error)),
        }
        return Ok(());
    }
    run_interactive(&mut core, options.demo)
}

fn run_interactive(core: &mut JarvisCore, demo: bool) -> std::result::Result<(), Box<dyn Error>> {
    println!("JARVIS Core prototype; synthetic demo: {demo}");
    println!("Enter text or :help. Path tools require explicit --allow-root roots.");
    let stdin = io::stdin();
    let mut lines = stdin.lock().lines();
    let mut cancel = CancelSource::new();
    loop {
        print!("> ");
        io::stdout().flush()?;
        let Some(line) = lines.next() else {
            break;
        };
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if matches!(trimmed, ":quit" | ":exit") {
            break;
        }
        if trimmed == ":help" {
            println!(":status | :confirm <id> | :deny <id> | :normal | :gaming | :pressure | :standby | :stop | :quit");
            continue;
        }
        if trimmed == ":status" {
            println!("{:#?}", core.status());
            continue;
        }
        if let Some(id) = trimmed.strip_prefix(":confirm ") {
            match core.confirm(id.trim(), &cancel.token()) {
                Ok(turn) => print_turn(&turn),
                Err(error) => eprintln!("error [{}]: {error}", error.category()),
            }
            continue;
        }
        if let Some(id) = trimmed.strip_prefix(":deny ") {
            match core.deny(id.trim()) {
                Ok(turn) => print_turn(&turn),
                Err(error) => eprintln!("error [{}]: {error}", error.category()),
            }
            continue;
        }
        if matches!(trimmed, ":normal" | ":gaming" | ":pressure") {
            let sample = ResourceSample {
                available_memory_bytes: if trimmed == ":pressure" { 0 } else { 8 * 1024 * 1024 * 1024 },
                memory_pressure: trimmed == ":pressure",
                foreground: if trimmed == ":gaming" {
                    ForegroundClass::Gaming
                } else {
                    ForegroundClass::Normal
                },
            };
            match core.observe_resource(sample, &cancel.token()) {
                Ok(update) => println!("resource={} unloaded={:?}", update.state.as_str(), update.unloaded_models),
                Err(error) => eprintln!("error [{}]: {error}", error.category()),
            }
            continue;
        }
        if trimmed == ":standby" {
            match core.standby(&cancel.token()) {
                Ok(update) => println!("resource={} unloaded={:?}", update.state.as_str(), update.unloaded_models),
                Err(error) => eprintln!("error [{}]: {error}", error.category()),
            }
            continue;
        }
        if trimmed == ":stop" {
            match core.emergency_stop(&cancel.token()) {
                Ok(unloaded) => println!("Stopped; unloaded={unloaded:?}"),
                Err(error) => eprintln!("error [{}]: {error}", error.category()),
            }
            cancel = CancelSource::new();
            continue;
        }
        match core.handle_text(trimmed, &cancel.token()) {
            Ok(turn) => print_turn(&turn),
            Err(error) => eprintln!("error [{}]: {error}", error.category()),
        }
    }
    Ok(())
}

fn print_turn(turn: &TurnResult) {
    println!("{}", turn.response);
    println!(
        "[{:?}/{:?}/{}/{}us/{}]",
        turn.route,
        turn.status,
        turn.language,
        turn.elapsed.as_micros(),
        turn.resource_state.as_str()
    );
}

fn parse_options() -> Result<Option<Options>> {
    let mut options = Options::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--demo" => options.demo = true,
            "--enable-write" => options.enable_write = true,
            "--enable-launch" => options.enable_launch = true,
            "--allow-root" => {
                let root = args.next().ok_or_else(|| {
                    CoreError::InvalidInput("--allow-root needs an absolute path".to_string())
                })?;
                let path = PathBuf::from(root);
                if !path.is_absolute() {
                    return Err(CoreError::InvalidInput(
                        "--allow-root requires an absolute path".to_string(),
                    ));
                }
                options.roots.push(path);
            }
            "--once" => {
                options.once = Some(args.next().ok_or_else(|| {
                    CoreError::InvalidInput("--once needs one text argument".to_string())
                })?);
            }
            "--help" | "-h" => return Ok(None),
            _ => {
                return Err(CoreError::InvalidInput(format!(
                    "Unknown argument '{arg}'"
                )))
            }
        }
    }
    Ok(Some(options))
}

fn print_usage() {
    println!("jarvis [--demo] [--allow-root ABSOLUTE_PATH]... [--enable-write] [--enable-launch] [--once TEXT]");
    println!("Demo adapters and the scripted model are synthetic. Write and launch always require confirmation.");
}
