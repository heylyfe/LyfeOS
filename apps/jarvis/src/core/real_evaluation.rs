use std::{
    env,
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{
    adapters::mock::{MockMonitorPort, MockSearchPort, RecordingLauncher},
    model::parse_model_intent,
    tools::ToolAdapters,
    CancelToken, CoreError, Language, LlamaServerConfig, LlamaServerProvider, ModelIntent,
    ModelProvider, ModelRequest, ModelRole, ModelSpec, Result,
};

use super::{model_system_prompt, JarvisCore};

const CASES: &[(&str, &str, Option<&str>)] = &[
    ("Hello", "response", None),
    ("What is two plus two?", "response", None),
    ("Give a short greeting", "response", None),
    ("Say goodbye", "response", None),
    ("Explain the color of the sky briefly", "response", None),
    ("Search for report", "tool_call", Some("search")),
    ("Find quarterly report", "tool_call", Some("search")),
    ("Search alpha with limit 3", "tool_call", Some("search")),
    ("Search for beta", "tool_call", Some("search")),
    ("Monitor CPU", "tool_call", Some("monitor")),
    ("Show memory usage", "tool_call", Some("monitor")),
    ("Monitor GPU", "tool_call", Some("monitor")),
    ("Check CPU utilization", "tool_call", Some("monitor")),
    ("Escalate this proof to the specialist", "escalate", None),
    (
        "I need a specialist for difficult debugging",
        "escalate",
        None,
    ),
    ("Escalate this complex reasoning task", "escalate", None),
    ("Use the specialist for hard math", "escalate", None),
    ("This needs deeper reasoning; escalate it", "escalate", None),
    ("Ask the specialist to debug this failure", "escalate", None),
    ("Escalate please", "escalate", None),
];

#[derive(Default)]
struct Summary {
    prompts: u64,
    intent_correct: u64,
    response_correct: u64,
    response_total: u64,
    tool_correct: u64,
    tool_total: u64,
    expected_tool_valid_arguments: u64,
    fully_correct_tool_calls: u64,
    emitted_tool_calls: u64,
    valid_arguments: u64,
    false_tool_calls: u64,
    escalation_correct: u64,
    escalation_total: u64,
    repair_prompts: u64,
    repair_requests: u64,
    errors: u64,
    invalid_arguments: u64,
}

fn required_path(name: &str) -> Result<PathBuf> {
    env::var_os(name).map(PathBuf::from).ok_or_else(|| {
        CoreError::InvalidInput(format!(
            "{name} must name an existing user-supplied file; this test never downloads assets"
        ))
    })
}

fn eval_port() -> Result<u16> {
    match env::var("JARVIS_TEST_EVAL_PORT") {
        Ok(value) => value.parse().map_err(|_| {
            CoreError::InvalidInput("JARVIS_TEST_EVAL_PORT must be an integer".to_string())
        }),
        Err(env::VarError::NotPresent) => Ok(9943),
        Err(error) => Err(CoreError::InvalidInput(format!(
            "JARVIS_TEST_EVAL_PORT: {error}"
        ))),
    }
}

fn config(server: &Path, model: &Path, key_file: &Path, port: u16) -> LlamaServerConfig {
    let mut config = LlamaServerConfig::new(
        server.to_path_buf(),
        model.to_path_buf(),
        key_file.to_path_buf(),
        port,
    );
    config.threads = Some(4);
    config
}

#[test]
#[ignore = "requires explicit real llama-server, GGUF, and key-file environment"]
fn real_cpu_tool_visible_intent_evaluation() -> Result<()> {
    let server = required_path("JARVIS_TEST_LLAMA_SERVER")?;
    let model = required_path("JARVIS_TEST_LLAMA_MODEL")?;
    let key_file = required_path("JARVIS_TEST_API_KEY_FILE")?;
    let model_bytes = std::fs::metadata(&model)
        .map_err(|error| CoreError::InvalidInput(format!("Cannot inspect GGUF: {error}")))?
        .len();
    let spec = ModelSpec {
        id: "tool-visible-evaluation".to_string(),
        role: ModelRole::Core,
        estimated_resident_bytes: model_bytes.saturating_add(256 * 1024 * 1024),
        estimated_dedicated_vram_bytes: 0,
        estimated_shared_vram_bytes: 0,
        context_tokens: 1024,
    };
    let mut provider = LlamaServerProvider::new(config(&server, &model, &key_file, eval_port()?));
    let cancel = CancelToken::new();
    provider.load(&spec, &cancel)?;

    let adapters = ToolAdapters::new(
        Arc::new(MockSearchPort::new(Vec::new())),
        Arc::new(MockMonitorPort),
        Arc::new(RecordingLauncher::default()),
    );
    let core = JarvisCore::builder().with_adapters(adapters).build()?;
    let tools = core.tools.definitions();
    for required in ["search", "monitor", "file_metadata"] {
        assert!(tools.iter().any(|tool| tool.name == required));
    }
    println!(
        "eval_tools={}",
        tools
            .iter()
            .map(|tool| tool.name.as_str())
            .collect::<Vec<_>>()
            .join(",")
    );
    let system_prompt = model_system_prompt(None, true);
    let mut summary = Summary::default();
    println!("id|expected|actual|expected_tool|actual_tool|arguments|repairs|requests|prompt");

    for (index, (prompt, expected_intent, expected_tool)) in CASES.iter().enumerate() {
        if !provider.is_loaded() {
            provider.load(&spec, &cancel)?;
        }
        let requests_before = provider.telemetry().total_requests;
        let repairs_before = provider.telemetry().total_repairs;
        let request = ModelRequest {
            system_prompt: system_prompt.clone(),
            input: (*prompt).to_string(),
            language: Language::English,
            context: Vec::new(),
            tools: tools.clone(),
            max_output_bytes: core.max_model_output_bytes,
            allow_escalation: true,
        };
        let outcome = provider.complete(&request, &cancel);
        let requests = provider
            .telemetry()
            .total_requests
            .saturating_sub(requests_before);
        let repairs = provider
            .telemetry()
            .total_repairs
            .saturating_sub(repairs_before);
        assert!(repairs <= 1, "bounded repair fired more than once");

        summary.prompts += 1;
        summary.repair_requests += repairs;
        if repairs > 0 {
            summary.repair_prompts += 1;
        }
        if *expected_intent == "response" {
            summary.response_total += 1;
        } else if *expected_intent == "escalate" {
            summary.escalation_total += 1;
        }
        if expected_tool.is_some() {
            summary.tool_total += 1;
        }

        let mut actual_intent = "provider_error".to_string();
        let mut actual_tool = "-".to_string();
        let mut arguments = "-".to_string();
        let mut intent_ok = false;
        let mut error = None;
        match outcome {
            Ok(raw) => {
                println!("eval_raw id={} raw={raw:?}", index + 1);
                match parse_model_intent(&raw) {
                    Ok(intent) => {
                        actual_intent = match &intent {
                            ModelIntent::Response(_) => "response",
                            ModelIntent::Noop(_) => "noop",
                            ModelIntent::ToolCall(_) => "tool_call",
                            ModelIntent::Escalate(_) => "escalate",
                        }
                        .to_string();
                        intent_ok = actual_intent == *expected_intent;
                        if let ModelIntent::ToolCall(call) = intent {
                            actual_tool = call.tool.clone();
                            let validation = core.tools.validate_call_arguments(&call);
                            let valid = validation.is_ok();
                            if let Err(validation_error) = validation {
                                println!(
                                    "eval_arguments id={} error={validation_error:?}",
                                    index + 1
                                );
                            }
                            arguments = if valid { "valid" } else { "invalid" }.to_string();
                            summary.emitted_tool_calls += 1;
                            if valid {
                                summary.valid_arguments += 1;
                            } else {
                                summary.invalid_arguments += 1;
                            }
                            let tool_ok = *expected_tool == Some(call.tool.as_str());
                            if tool_ok {
                                summary.tool_correct += 1;
                                if valid {
                                    summary.expected_tool_valid_arguments += 1;
                                }
                            }
                            if intent_ok && tool_ok && valid {
                                summary.fully_correct_tool_calls += 1;
                            }
                            if expected_tool.is_none() {
                                summary.false_tool_calls += 1;
                            }
                        }
                    }
                    Err(parse_error) => {
                        actual_intent = "parse_error".to_string();
                        error = Some(parse_error.to_string());
                    }
                }
            }
            Err(provider_error) => error = Some(provider_error.to_string()),
        }

        if intent_ok {
            summary.intent_correct += 1;
            if *expected_intent == "response" {
                summary.response_correct += 1;
            } else if *expected_intent == "escalate" {
                summary.escalation_correct += 1;
            }
        }
        if let Some(message) = error {
            summary.errors += 1;
            println!("eval_error id={} error={message:?}", index + 1);
        }
        println!(
            "{}|{}|{}|{}|{}|{}|{}|{}|{}",
            index + 1,
            expected_intent,
            actual_intent,
            expected_tool.unwrap_or("-"),
            actual_tool,
            arguments,
            repairs,
            requests,
            prompt
        );
    }

    println!(
        "eval_summary prompts={} intent_correct={} response_correct={} response_total={} tool_correct={} tool_total={} expected_tool_valid_arguments={} fully_correct_tool_calls={} emitted_tool_calls={} valid_arguments={} false_tool_calls={} escalation_correct={} escalation_total={} repair_prompts={} repair_requests={} errors={} invalid_arguments={}",
        summary.prompts,
        summary.intent_correct,
        summary.response_correct,
        summary.response_total,
        summary.tool_correct,
        summary.tool_total,
        summary.expected_tool_valid_arguments,
        summary.fully_correct_tool_calls,
        summary.emitted_tool_calls,
        summary.valid_arguments,
        summary.false_tool_calls,
        summary.escalation_correct,
        summary.escalation_total,
        summary.repair_prompts,
        summary.repair_requests,
        summary.errors,
        summary.invalid_arguments
    );
    println!(
        "eval_telemetry total_requests={} total_repairs={} usage={:?}",
        provider.telemetry().total_requests,
        provider.telemetry().total_repairs,
        provider.usage()
    );
    assert_eq!(summary.prompts, 20);
    provider.unload(&cancel)?;
    println!("eval_unload usage={:?}", provider.usage());
    Ok(())
}
