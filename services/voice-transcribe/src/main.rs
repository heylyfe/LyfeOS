mod engine;
mod options;
mod session;

use lyfe_voice::asr::{ServedReply, ServedRequest};
use lyfe_voice::audio::AudioData;
use lyfe_voice::core_contract::run_asr_stdio_worker;
use session::SpeechEngine;
use std::io::{BufRead, Write};

fn answer(engine: &mut impl SpeechEngine, line: &str) -> Result<String, String> {
    let request: ServedRequest = serde_json::from_str(line).map_err(|error| error.to_string())?;
    let pcm = AudioData::read(&request.input)
        .and_then(|audio| audio.resampled(16_000))
        .map_err(|error| error.to_string())?
        .to_mono();
    let said = session::read(engine, &pcm, request.language.as_str())?;
    let texts: Vec<String> = said.into_iter().map(|(_, text)| text).collect();
    Ok(texts.join(" "))
}

/// Keeps the model loaded and answers one request a line until `input` ends.
fn serve(
    engine: &mut impl SpeechEngine,
    input: impl BufRead,
    mut output: impl Write,
) -> Result<(), String> {
    for line in input.lines() {
        let reply = match line
            .map_err(|error| error.to_string())
            .and_then(|line| answer(engine, &line))
        {
            Ok(text) => ServedReply::Text(text),
            Err(error) => ServedReply::Error(error),
        };
        let reply = serde_json::to_string(&reply).map_err(|error| error.to_string())?;
        writeln!(output, "{reply}")
            .and_then(|()| output.flush())
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn run() -> Result<(), String> {
    let Some(options) = options::parse(std::env::args().skip(1))? else {
        println!("{}", options::USAGE);
        return Ok(());
    };
    if options.serve {
        let mut engine = engine::TranscribeCpp::load(&options)?;
        return serve(
            &mut engine,
            std::io::stdin().lock(),
            std::io::stdout().lock(),
        );
    }
    match engine::TranscribeCpp::load(&options) {
        Ok(engine) => run_asr_stdio_worker(&mut session::Worker::new(engine))
            .map_err(|error| error.to_string()),
        Err(error) => {
            // The app reads the protocol, not stderr, so it has to hear why here.
            run_asr_stdio_worker(&mut session::Unavailable(error.clone()))
                .map_err(|error| error.to_string())?;
            Err(error)
        }
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("transcribe-worker: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ops::Range;

    /// Hears speech where the audio is loud.
    struct Loud;

    impl SpeechEngine for Loud {
        fn find_speech(&mut self, pcm: &[f32], _: usize) -> Result<Vec<Range<usize>>, String> {
            let loud = pcm.iter().position(|sample| *sample > 0.1);
            Ok(loud.map(|at| at..at + 1).into_iter().collect())
        }

        fn transcribe(&mut self, pcm: &[f32], language: &str) -> Result<String, String> {
            Ok(format!("{} {language}", pcm.len()))
        }
    }

    #[test]
    fn serving_answers_every_line_and_goes_on_after_a_bad_one() {
        let folder = std::env::temp_dir().join(format!("transcribe-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let wav = |name: &str, level: f32| {
            let path = folder.join(name);
            let audio = AudioData::mono(vec![level; 1_600], 16_000);
            audio.write_wav(&path).unwrap();
            serde_json::to_string(&path).unwrap()
        };
        let input = format!(
            "{{\"input\":{},\"language\":\"fr\"}}\nnonsense\n{{\"input\":{},\"language\":\"en\"}}\n",
            wav("loud.wav", 0.5),
            wav("quiet.wav", 0.0),
        );
        let mut output = Vec::new();
        serve(&mut Loud, input.as_bytes(), &mut output).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        let output = String::from_utf8(output).unwrap();
        let lines: Vec<&str> = output.lines().collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], r#"{"text":"1600 fr"}"#);
        assert!(lines[1].starts_with(r#"{"error":"#));
        assert_eq!(lines[2], r#"{"text":""}"#);
    }
}
