use screenshot::{ClipboardPayload, Frame, Rect};
use std::hint::black_box;
use std::time::Instant;

fn main() {
    let iterations = std::env::args()
        .nth(1)
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(10)
        .clamp(1, 1000);
    let (width, height) = (1920, 1080);
    let mut pixels = vec![0; width * height * 4];
    for (index, pixel) in pixels.chunks_exact_mut(4).enumerate() {
        let x = index % width;
        let y = index / width;
        pixel.copy_from_slice(&[(x + y) as u8, x as u8, y as u8, 255]);
    }
    let frame = Frame::packed_bgra(width as u32, height as u32, pixels).unwrap();
    let crop = Rect::new(100, 100, 1100, 700);
    let mut crop_samples = Vec::new();
    let mut dib_samples = Vec::new();
    let mut png_samples = Vec::new();
    let mut payload = None;
    for _ in 0..iterations {
        let start = Instant::now();
        let cropped = frame.crop(crop).unwrap();
        crop_samples.push(elapsed_ms(start));
        let start = Instant::now();
        let built = ClipboardPayload::new(black_box(cropped)).unwrap();
        dib_samples.push(elapsed_ms(start));
        let start = Instant::now();
        black_box(built.render_png().unwrap());
        png_samples.push(elapsed_ms(start));
        payload = Some(built);
    }
    let payload = payload.expect("at least one iteration runs");
    println!(
        "platform={} capture=not_measured clipboard=not_measured windows_runtime={}",
        std::env::consts::OS,
        cfg!(windows),
    );
    println!("fixture={width}x{height} crop=1000x600 iterations={iterations}");
    print_samples("crop_ms", &crop_samples);
    print_samples("dib_and_dibv5_ms", &dib_samples);
    print_samples("png_ms", &png_samples);
    println!("payload_bytes={}", payload.byte_len());
}

fn elapsed_ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

fn print_samples(name: &str, samples: &[f64]) {
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let middle = sorted.len() / 2;
    let median = if sorted.len() % 2 == 0 {
        (sorted[middle - 1] + sorted[middle]) / 2.0
    } else {
        sorted[middle]
    };
    println!(
        "{name}: median={median:.3} min={:.3} max={:.3} samples={samples:?}",
        sorted[0],
        sorted[sorted.len() - 1],
    );
}
