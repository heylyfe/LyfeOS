use lyfe_voice::asr::MockAsrProvider;
use lyfe_voice::contract::Language;
use lyfe_voice::core_contract::{run_asr_stdio_worker, ContractSpeechToText};
use lyfe_voice::error::{VoiceError, VoiceResult};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

fn run() -> VoiceResult<()> {
    let mut pid_file: Option<PathBuf> = None;
    let mut startup_delay = Duration::ZERO;
    let mut args = std::env::args().skip(1);
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--pid-file" => {
                pid_file =
                    Some(PathBuf::from(args.next().ok_or_else(|| {
                        VoiceError::InvalidConfig("missing PID path".into())
                    })?))
            }
            "--startup-delay-ms" => {
                startup_delay = Duration::from_millis(
                    args.next()
                        .ok_or_else(|| VoiceError::InvalidConfig("missing delay".into()))?
                        .parse()
                        .map_err(|_| VoiceError::InvalidConfig("invalid delay".into()))?,
                )
            }
            _ => return Err(VoiceError::InvalidConfig("unknown test argument".into())),
        }
    }
    if let Some(path) = pid_file {
        std::fs::write(path, format!("{}\n", std::process::id()))?;
    }
    std::thread::sleep(startup_delay);
    let provider = Arc::new(MockAsrProvider::new("hello from worker", Language::English));
    let mut handler = ContractSpeechToText::with_defaults(provider)?;
    run_asr_stdio_worker(&mut handler)
}

fn main() {
    if let Err(error) = run() {
        eprintln!("dictation-test-worker: {error}");
        std::process::exit(1);
    }
}
