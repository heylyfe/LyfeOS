use sketch::{BrushTip, Color, Dab, Document, Point};
use std::time::Instant;

fn main() {
    let mut document = Document::new(4096, 4096).expect("benchmark canvas");
    let context = document.begin_paint().expect("benchmark layer");
    let started = Instant::now();
    for index in 0..10_000i32 {
        let dab = Dab {
            centre: Point::new(
                f64::from((index * 37) % 4096),
                f64::from((index * 91) % 4096),
            ),
            radius: 30.0,
            hardness: 0.8,
            opacity: 0.8,
            flow: 0.5,
            tip: BrushTip::Round,
            wet_edges: false,
        };
        document
            .paint_dab(&context, &dab, Color::rgb(24, 69, 245), false)
            .expect("benchmark dab");
    }
    let elapsed = started.elapsed();
    let canvas = document
        .active_layer()
        .and_then(|layer| layer.canvas())
        .expect("benchmark canvas layer");
    println!("platform={}", std::env::consts::OS);
    println!("dabs=10000");
    println!("dab_diameter_px=60");
    println!("canvas=4096x4096");
    println!("elapsed_ms={}", elapsed.as_secs_f64() * 1000.0);
    println!("allocated_tiles={}", canvas.allocated_tiles());
    println!("estimated_canvas_bytes={}", canvas.memory_bytes());
    match peak_memory_bytes() {
        Some(bytes) => println!("peak_rss_bytes={bytes}"),
        None => println!("peak_rss_bytes=unavailable"),
    }
    println!("windows_runtime_tested=false");
}

#[cfg(target_os = "linux")]
fn peak_memory_bytes() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    status.lines().find_map(|line| {
        line.strip_prefix("VmHWM:")
            .and_then(|value| value.trim().strip_suffix("kB"))
            .and_then(|value| value.trim().parse::<u64>().ok())
            .map(|kib| kib * 1024)
    })
}

#[cfg(not(target_os = "linux"))]
fn peak_memory_bytes() -> Option<u64> {
    None
}
