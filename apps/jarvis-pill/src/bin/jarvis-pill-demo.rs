//! Plays a scripted JARVIS turn (wake, listen, think, speak, done, then an
//! error) so the pill can be seen without Voice or a model.
//!
//!   jarvis-pill-demo                      Windows: shows the real overlay
//!   jarvis-pill-demo --frames DIR [--scale 1.5]   any OS: writes PPM frames
//!   add --reduced-motion to either

use std::time::{Duration, Instant};

use jarvis_pill::{paint, Colors, PillConfig, PillInput, PillModel};

/// (ms from start, input)
fn script() -> Vec<(u64, PillInput)> {
    vec![
        (0, PillInput::Woken),
        (700, PillInput::SpeechStarted),
        (2300, PillInput::Heard),
        (
            4100,
            PillInput::SpeakingStarted {
                duration_ms: Some(2400),
            },
        ),
        (6500, PillInput::SpeakingFinished),
        (8000, PillInput::Woken),
        (
            8900,
            PillInput::Failed {
                reason: "Microphone problem".into(),
            },
        ),
    ]
}
const END_MS: u64 = 12_000;

/// Made-up speech envelope standing in for Voice's `rms_dbfs`.
fn fake_dbfs(ms: u64) -> f32 {
    if !(700..2300).contains(&ms) {
        return -70.0;
    }
    let t = ms as f32 / 1000.0;
    -40.0 + 22.0 * ((t * 9.0).sin() * 0.5 + 0.5) * ((t * 2.3).sin() * 0.4 + 0.6)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let reduced = args.iter().any(|a| a == "--reduced-motion");
    let config = PillConfig {
        reduced_motion: reduced,
        ..PillConfig::default()
    };
    match flag("--frames") {
        Some(dir) => {
            let scale = flag("--scale").and_then(|s| s.parse().ok()).unwrap_or(1.5);
            write_frames(&dir, scale, config);
        }
        None => run_overlay(config),
    }
}

/// 30 fps PPM frames composited over a plain grey desktop.
fn write_frames(dir: &str, scale: f32, config: PillConfig) {
    std::fs::create_dir_all(dir).expect("create frames dir");
    let colors = Colors::from_tokens();
    let start = Instant::now();
    let mut model = PillModel::new(config, start);
    let mut script = script().into_iter().peekable();
    let step = 1000 / 30;
    for (n, ms) in (0..END_MS).step_by(step as usize).enumerate() {
        let now = start + Duration::from_millis(ms);
        while script.peek().is_some_and(|(at, _)| *at <= ms) {
            model.apply(script.next().unwrap().1, now);
        }
        model.set_mic_level_dbfs(fake_dbfs(ms), now);
        model.tick(now);
        let (w, h) = jarvis_pill::paint::canvas_size(scale);
        let canvas = model.frame(now).map(|f| paint(&f, scale, &colors));
        let bg = [0xC8u8, 0xCC, 0xD4];
        let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
        for i in 0..(w * h) as usize {
            for (k, b) in bg.iter().enumerate() {
                let (src, a) = canvas.as_ref().map_or((0.0, 0.0), |c| {
                    (
                        c.pixels[i * 4 + 2 - k] as f32,
                        c.pixels[i * 4 + 3] as f32 / 255.0,
                    )
                });
                out.push((src + *b as f32 * (1.0 - a)).round() as u8);
            }
        }
        std::fs::write(format!("{dir}/frame{n:04}.ppm"), out).expect("write frame");
    }
    println!("wrote {} frames to {dir}", END_MS / step);
}

#[cfg(windows)]
fn run_overlay(config: PillConfig) {
    use jarvis_pill::windows::Overlay;
    use jarvis_pill::PillRenderer;

    let mut overlay = Overlay::new().expect("create overlay window");
    let start = Instant::now();
    let mut model = PillModel::new(config, start);
    let mut script = script().into_iter().peekable();
    loop {
        let now = Instant::now();
        let ms = (now - start).as_millis() as u64;
        if ms >= END_MS {
            break;
        }
        while script.peek().is_some_and(|(at, _)| *at <= ms) {
            model.apply(script.next().unwrap().1, now);
        }
        model.set_mic_level_dbfs(fake_dbfs(ms), now);
        model.tick(now);
        match model.frame(now) {
            Some(frame) => overlay.show(&frame).expect("draw pill"),
            None => overlay.hide().expect("hide pill"),
        }
        overlay.pump();
        // Real callers sleep until next_wakeup or the next event; the demo
        // also needs to wake for its script, so it just runs at ~60 Hz.
        std::thread::sleep(Duration::from_millis(16));
    }
}

#[cfg(not(windows))]
fn run_overlay(_: PillConfig) {
    eprintln!("The overlay is Windows only. Use --frames DIR to render frames.");
    std::process::exit(2);
}
